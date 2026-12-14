"""Synthetic "Compare records" page tests; these use no game data."""
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import body_dossier
import brake_dossier
from dossier_common import NOTICE_LINKS, rights_notice
import record_compare
import record_dossier
import setup_dossier
from text_database import (BODY_FIELD_COUNTS, BODY_FIELD_STORES, BRAKE_FIELD_STORES, DATABASES, ENGINE_FIELD_COUNTS, ENGINE_FIELD_STORES,
                           GEARBOX_FIELD_STORES, REPO_ROOT, RESOLVED_TYRE_TABLES, TYRE_SCALAR_STORES, ZERO_FILLED,
                           SETUP_FIELD_STORES, effective_body_fields, effective_brake_fields, effective_engine_fields,
                           effective_setup_fields,
                           effective_scalars, engine_field_counts, load_known_tags, read_database,
                           resolve_body_lists, resolve_tyre_tables, scalar_counts, table_sources, tyre_table_provenance,
                           untagged_inherit_consequences)
import tyre_dossier

from test_record_dossier import EVIDENCE, PE, STATUS, with_engine_fields

SCRIPT = REPO_ROOT / "scripts/record_compare.py"
KNOWN_TAGS = load_known_tags(REPO_ROOT / "analysis/tags.json")
# Three complete gearboxes. 0.2 and 0.20, 1 and 1.0, are one number written two ways; TORSON and torson are two words.
# RALLY declares its tags out of offset order, so the columns cannot follow the file's order.
COMPARE_GEARBOXES = """// Gearboxes for the compare page
:TYPE ROAD
:CLUTCH_SPEED 0.2
:CLUTCH_MAX_POWER 2000
:TRANSMISSION_TYPE MANUAL
:TORQUE_SHIFT 0.0
:DRIVE_TYPE FRONT_WHEELS
:DRIVE_SPLIT 0.5
:DIFF_TYPE TORSON
:ANTI_WHEELSPIN 1
:ANTI_WHEELSKID 0

:TYPE TRACK
:CLUTCH_SPEED 0.20
:CLUTCH_MAX_POWER 3000
:TRANSMISSION_TYPE MANUAL
:TORQUE_SHIFT 0.5
:DRIVE_TYPE REAR_WHEELS
:DRIVE_SPLIT 1
:DIFF_TYPE QUAIFE
:ANTI_WHEELSPIN 1.0
:ANTI_WHEELSKID 0

:TYPE RALLY
:ANTI_WHEELSKID 1
:DIFF_TYPE torson
:DRIVE_SPLIT 1.0
:DRIVE_TYPE REAR_WHEELS
:TORQUE_SHIFT 0.0
:TRANSMISSION_TYPE MANUAL
:CLUTCH_MAX_POWER 3000
:CLUTCH_SPEED 0.15
:ANTI_WHEELSPIN 0
:END
"""
# Engines for the compare page. DEFAULT_TRACK is a root that does not declare every tag. CHILD inherits it and
# declares its own MAX_RPM after INHERIT_TYPE, so the table it inherits was parsed with DEFAULT_TRACK's MAX_RPM;
# CAPACITY 6 and 6.0 are one number. GRANDCHILD inherits through CHILD (ASPIRATION_TYPE comes two steps away) and
# parses its own table with CHILD's MAX_RPM. INDIGO has the demo's colon-less line, padded with comment lines onto
# line 1410, where text_database.APPLIED_UNTAGGED_INHERIT lists it, so it inherits DEFAULT_TRACK through it, and
# INDIGO_CHILD inherits through INDIGO. LONER has a colon-less line that is not allow-listed, a declaration before it
# and a table parsed before its MAX_RPM.
COMPARE_ENGINES = """// Engines for the compare page
:TYPE DEFAULT_TRACK
:LOCATION_TYPE MID
:CAPACITY 6.0
:ASPIRATION_TYPE NORMAL
:MAX_RPM 7000.00
:TORQUE_MODIFIER 1.5
:TORQUE_ARRAY
0.0 100.0
1000.0 200.0
7000.0 150.0

:TYPE CHILD
:INHERIT_TYPE DEFAULT_TRACK
:CAPACITY 6
:MAX_RPM 8000
:TORQUE_MODIFIER 1.8

:TYPE GRANDCHILD
:INHERIT_TYPE CHILD
:LOCATION_TYPE REAR
:TORQUE_ARRAY
0.0 50.0
:TORQUE_MODIFIER 2.0

{padding}:TYPE INDIGO
INHERIT_TYPE DEFAULT_TRACK
:ASPIRATION_TYPE TURBO
:MAX_RPM 7000.0
:TORQUE_ARRAY
0.0 1.0

:TYPE INDIGO_CHILD
:INHERIT_TYPE INDIGO
:TORQUE_MODIFIER 3.0

:TYPE LONER
:FUEL_CUTOFF 0.5
INHERIT_TYPE CHILD
:TORQUE_ARRAY
0.0 2.0
:MAX_RPM 5000
:END
"""
# How many lines the padding moves INDIGO and the records after it.
SHIFT = 1410 - 27
COMPARE_ENGINES = COMPARE_ENGINES.replace("{padding}", "//\n" * SHIFT)
BASIS = '<a href="questions.html#indigo"><span class="label">static instruction evidence</span></a>'


def one_line_less(text):
    """Drop one padding line, so that INDIGO's line stays on 1410 after a line is inserted above it."""
    return text.replace("//\n", "", 1)
ENGINE_NAMES = ["DEFAULT_TRACK", "CHILD", "GRANDCHILD", "INDIGO", "INDIGO_CHILD", "LONER"]
# Tyres for the compare page. ROOT declares every table and no MASS, so every tyre's MASS is zero-filled. OFFROAD
# inherits ROOT and declares its own VERTICAL_LOAD and WIDTH 0.250 (0.25 written another way). CHILD inherits OFFROAD:
# its TYRE_GRIP_DEPTH and its LONGITUDINAL_COMBINED_VALUES come two steps away, from ROOT; it declares
# ROAD_MAGIC_GRIP_NUMBER 1 (ROOT's 1.0 written another way) and an unmapped LOCATION_TYPE.
COMPARE_TYRES = """// Tyres for the compare page
:TYPE ROOT
:RADIUS 0.5
:WIDTH 0.25
:TYRE_GRIP_DEPTH 0.100
:ROAD_MAGIC_GRIP_NUMBER 1.0
:LONGITUDINAL_COMBINED_VALUES
0 1.0
:LATERAL_COMBINED_VALUES
0 1.0
:VERTICAL_LOAD
0 1.0
:CAMBER_THRUST
0 1.0
:SOUND_INFO
:TYPE TYRE_SAMPLE_TYPE_SQUEAK
:VALUE 2
0 0.0
1 0.5
:START_RPM 1500

:TYPE OFFROAD
:INHERIT_TYPE ROOT
:WIDTH 0.250
:OFFROAD_MAGIC_GRIP_NUMBER 40
:VERTICAL_LOAD
0 2.0

:TYPE CHILD
:INHERIT_TYPE OFFROAD
:RADIUS 0.50
:ROAD_MAGIC_GRIP_NUMBER 1
:LOCATION_TYPE REAR
:END
"""
TYRE_NAMES = ["ROOT", "OFFROAD", "CHILD"]
# Brakes for the compare page. 5.0 and 5, 0000.0 and 0.0, 500.00 and 500, 6000.00 and 6000.0 are one number written two
# ways; TRACK declares its tags out of payload order, so the columns cannot follow the file's order.
COMPARE_BRAKES = """// Brakes for the compare page
:TYPE ROAD
:BRAKE_SPEED 5.0
:BRAKE_RADIUS 0.24 0.24
:BRAKE_MAX_FORCE 400.00 6000.00
:ADDITIONAL_BRAKING 11000.0

:TYPE TRACK
:ADDITIONAL_BRAKING 0000.0
:BRAKE_MAX_FORCE 500.00 6000.0
:BRAKE_RADIUS 0.22 0.3000
:BRAKE_SPEED 5

:TYPE TRACK_STRONG
:BRAKE_SPEED 5.0
:BRAKE_RADIUS 0.22 0.22
:BRAKE_MAX_FORCE 500 7000.00
:ADDITIONAL_BRAKING 0.0
:END
"""
BRAKE_NAMES = ["ROAD", "TRACK", "TRACK_STRONG"]
# Bodies for the compare page. ROOT declares DIMENSIONS as zeros after its two COLLISION_SPHERE lines, so
# derive_body_dimensions stores 1.0, 1.0 and 2.75 in their place; it declares no MODEL_DOWNFORCE_FACTOR, and its
# BUMPER_HEIGHT writes a comma after its first value. OTHER is a second root, with 0.420 for ROOT's 0.42. CHILD inherits
# ROOT: it keeps its own OBJECT_3D_SHAPE, its DIMENSIONS and MODEL_CD_FACTOR declared before INHERIT_TYPE are
# overwritten (the second with a "Possibly overwriting" warning), and it declares MODEL_DOWNFORCE_FACTOR 2.00 (OTHER's 2
# written another way) after it. GRANDCHILD inherits through CHILD and declares MODEL_CD_FACTOR 0.4200.
COMPARE_BODIES = """// Bodies for the compare page
:TYPE ROOT
:GENERIC_BODY_FLAG 1
:OPEN_TOP 0
:MASS BODYWORK 20.00 0.5 0.5 0.5
:COLLISION_SPHERE 0.0 0.5 1.0 0.5
:COLLISION_SPHERE 0.0 0.5 -1.0 0.25
:DIMENSIONS 0.0 0.0 0.0
:OBJECT_3D_SHAPE ROOTSHAPE
:BUMPER_HEIGHT 0.42, 0.42
:MODEL_CD_FACTOR 0.42
:AEROFOIL
        :TYPE REAR_SPOILER
        :POSITION -0.9 1.03 -1.3
        :POSITION 0.9 1.03 -1.3
        :POSITION 0.9 1.17 -2.25
        :POSITION -0.9 1.17 -2.25
:TYPE OTHER
:OPEN_TOP 1
:BUMPER_HEIGHT 0.420 0.5
:MODEL_CD_FACTOR 0.420
:MODEL_DOWNFORCE_FACTOR 2
:DIMENSIONS 1.0 2.0 3.0
:OBJECT_3D_SHAPE ROOTSHAPE
:TYPE CHILD
:OBJECT_3D_SHAPE CHILDSHAPE
:DIMENSIONS 1.0 2.0 3.0
:MODEL_CD_FACTOR 0.5
:INHERIT_TYPE ROOT
:MODEL_DOWNFORCE_FACTOR 2.00
:MASS DRIVER 75.0 0.4 0.6 0.0
:TYPE GRANDCHILD
:INHERIT_TYPE CHILD
:OBJECT_3D_SHAPE GRANDSHAPE
:MODEL_CD_FACTOR 0.4200
:END
"""
BODY_NAMES = ["ROOT", "OTHER", "CHILD", "GRANDCHILD"]
# The ten stored payload offsets, in order, with the tag and the value's position each holds.
BODY_COLUMNS = [("GENERIC_BODY_FLAG", "0x00", "one value"), ("OPEN_TOP", "0x1c", "one value"),
                ("BUMPER_HEIGHT", "0x30", "1st of 2"), ("BUMPER_HEIGHT", "0x34", "2nd of 2"),
                ("MODEL_CD_FACTOR", "0x3c", "one value"), ("MODEL_DOWNFORCE_FACTOR", "0x40", "one value"),
                ("DIMENSIONS", "0x4c", "1st of 3"), ("DIMENSIONS", "0x50", "2nd of 3"), ("DIMENSIONS", "0x54", "3rd of 3"),
                ("OBJECT_3D_SHAPE", "0x5c", "one value")]
# Setups for the compare page. ROAD declares its tags out of payload order, with a GEARING_ARRAY, a MASS line and an
# untagged line, none of which gets a column; it writes BRAKE_PAD_FRICTION's two values as 0.5 and 0.50. TRACK
# declares few tags, BRAKE_DISTRIBUTION as 0.8 where ROAD writes 0.80, and RELAXATION_LENGTH as 1. CHILD inherits ROAD
# after declaring a BRAKE_DISTRIBUTION the copy overwrites, then declares RELAXATION_LENGTH 1.0. GRANDCHILD inherits
# through CHILD, so its BRAKE_DISTRIBUTION comes two steps away. No setup declares CAR_GROUND_CLEARANCE.
COMPARE_SETUPS = """// Setups for the compare page
:CAR_TYPE ROAD
:RELAXATION_LENGTH 0.75
:SUSPENSION_MOE 30000.00, 31000.00
:GEARING_ARRAY 2
\t-1, -5.00
\t0, 2.70
:BRAKE_PAD_FRICTION 0.5, 0.50
:BRAKE_DISTRIBUTION 0.80
:MASS BALLAST, 100.00, 0.00, 0.4, 1.0
:WHEEL_TOE_IN 0.00, 0.00
/ F150 1998

:CAR_TYPE TRACK
:SUSPENSION_MIN_EXTENSION -0.675, -0.68
:BRAKE_DISTRIBUTION 0.8
:RELAXATION_LENGTH 1

:CAR_TYPE CHILD
:BRAKE_DISTRIBUTION 0.9
:INHERIT_TYPE ROAD
:RELAXATION_LENGTH 1.0

:CAR_TYPE GRANDCHILD
:INHERIT_TYPE CHILD
:WHEEL_TOE_IN 0.1, 0.0
:END
"""
SETUP_NAMES = ["ROAD", "TRACK", "CHILD", "GRANDCHILD"]


BODY_LISTS = ["MASS", "COLLISION_SPHERE", "AEROFOIL"]
# The six stored payload offsets, in order, with the tag and the value's position each holds.
BRAKE_COLUMNS = [("BRAKE_SPEED", "0x14", "one value"), ("BRAKE_RADIUS", "0x1c", "1st of 2"),
                 ("BRAKE_RADIUS", "0x20", "2nd of 2"), ("BRAKE_MAX_FORCE", "0x28", "1st of 2"),
                 ("BRAKE_MAX_FORCE", "0x2c", "2nd of 2"), ("ADDITIONAL_BRAKING", "0x30", "one value")]
# Each brake's values as written, in payload offset order, and the line each is on.
BRAKE_WRITTEN = {"ROAD": ["5.0", "0.24", "0.24", "400.00", "6000.00", "11000.0"],
                 "TRACK": ["5", "0.22", "0.3000", "500.00", "6000.0", "0000.0"],
                 "TRACK_STRONG": ["5.0", "0.22", "0.22", "500", "7000.00", "0.0"]}
BRAKE_LINES = {"ROAD": [3, 4, 4, 5, 5, 6], "TRACK": [12, 11, 11, 10, 10, 9], "TRACK_STRONG": [15, 16, 16, 17, 17, 18]}
NAMES = ["ROAD", "TRACK", "RALLY"]
# Each gearbox's declarations as written, in offset order, and the line each is on.
WRITTEN = {"ROAD": ["0.2", "2000", "0.0", "0.5", "MANUAL", "TORSON", "FRONT_WHEELS", "1", "0"],
           "TRACK": ["0.20", "3000", "0.5", "1", "MANUAL", "QUAIFE", "REAR_WHEELS", "1.0", "0"],
           "RALLY": ["0.15", "3000", "0.0", "1.0", "MANUAL", "torson", "REAR_WHEELS", "0", "1"]}
LINES = {"ROAD": [3, 4, 6, 8, 5, 9, 7, 10, 11], "TRACK": [14, 15, 17, 19, 16, 20, 18, 21, 22],
         "RALLY": [32, 31, 29, 27, 30, 26, 28, 33, 25]}


class Links(HTMLParser):
    def __init__(self, page):
        super().__init__()
        self.ids, self.hrefs = [], []
        self.feed(page)

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "id" in attrs:
            self.ids.append(attrs["id"])
        if tag == "a":
            self.hrefs.append(attrs["href"])


def write_database(game, stem, text):
    path = game / DATABASES[stem]
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(text.replace("\n", "\r\n").encode("ascii"))
    return path


def write_gearboxes(game, text):
    return write_database(game, "gearboxes", text)


def write_engines(game, text=COMPARE_ENGINES):
    """Write ENGDATA.DAT under game and return engines.json as text_database.py writes it."""
    write_database(game, "engines", text)
    return with_engine_fields(read_database(game, DATABASES["engines"], KNOWN_TAGS))


def write_brakes(game, text=COMPARE_BRAKES):
    """Write BRAKDATA.DAT under game and return brakes.json as text_database.py writes it."""
    write_database(game, "brakes", text)
    database = read_database(game, DATABASES["brakes"], KNOWN_TAGS)
    return {**database, "effective_fields": effective_brake_fields(database["records"])}


def write_bodies(game, text=COMPARE_BODIES):
    """Write BODYDATA.DAT under game and return bodies.json as text_database.py writes it."""
    write_database(game, "bodies", text)
    database = read_database(game, DATABASES["bodies"], KNOWN_TAGS)
    records = database["records"]
    return json.loads(json.dumps({**database, "effective_fields": effective_body_fields(records),
                                  "lists": resolve_body_lists(records)}))


def write_setups(game, text=COMPARE_SETUPS):
    """Write CARSETUP.DAT under game and return setups.json bare, as scripts/build_research.py writes it."""
    write_database(game, "setups", text)
    return json.loads(json.dumps(read_database(game, DATABASES["setups"], KNOWN_TAGS)))


def with_tyre_fields(database):
    """tyres.json with the resolved tables, provenance and effective scalars text_database.py adds."""
    records = database["records"]
    return {**database, "resolved_tables": resolve_tyre_tables(records),
            "table_provenance": tyre_table_provenance(records), "effective_scalars": effective_scalars(records)}


def write_tyres(game, text=COMPARE_TYRES):
    """Write TYREDATA.DAT under game and return tyres.json as text_database.py writes it."""
    write_database(game, "tyres", text)
    return with_tyre_fields(read_database(game, DATABASES["tyres"], KNOWN_TAGS, sound_info=True))


class CompareTestCase(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.game = self.root / "game"
        self.output = self.root / "dossier" / record_compare.PAGE
        self.pe = self.root / "pe.json"
        self.pe.write_text(json.dumps(PE), encoding="utf-8")

    def database(self, text=COMPARE_GEARBOXES):
        """Write GEARDATA.DAT under the game directory and return gearboxes.json as text_database.py parses it."""
        write_gearboxes(self.game, text)
        return read_database(self.game, DATABASES["gearboxes"], KNOWN_TAGS)

    def engines(self, text=COMPARE_ENGINES):
        """Write ENGDATA.DAT under the game directory and return engines.json as text_database.py writes it."""
        return write_engines(self.game, text)

    def tyres(self, text=COMPARE_TYRES):
        """Write TYREDATA.DAT under the game directory and return tyres.json as text_database.py writes it."""
        return write_tyres(self.game, text)

    def brakes(self, text=COMPARE_BRAKES):
        """Write BRAKDATA.DAT under the game directory and return brakes.json as text_database.py writes it."""
        return write_brakes(self.game, text)

    def bodies(self, text=COMPARE_BODIES):
        """Write BODYDATA.DAT under the game directory and return bodies.json as text_database.py writes it."""
        return write_bodies(self.game, text)

    def setups(self, text=COMPARE_SETUPS):
        """Write CARSETUP.DAT under the game directory and return setups.json bare."""
        return write_setups(self.game, text)

    def build(self, database=None, engines=None, engine_counts=None, tyres=None, tyre_counts=None, brakes=None,
              bodies=None, body_counts=None, manifest=None, setups=None):
        database = self.database() if database is None else database
        engines = self.engines() if engines is None else engines
        tyres = self.tyres() if tyres is None else tyres
        brakes = self.brakes() if brakes is None else brakes
        bodies = self.bodies() if bodies is None else bodies
        setups = self.setups() if setups is None else setups
        path, engines_path = self.root / "gearboxes.json", self.root / "engines.json"
        tyres_path, status = self.root / "tyres.json", self.root / "status.json"
        brakes_path, bodies_path = self.root / "brakes.json", self.root / "bodies.json"
        path.write_text(json.dumps(database), encoding="utf-8")
        engines_path.write_text(json.dumps(engines), encoding="utf-8")
        tyres_path.write_text(json.dumps(tyres), encoding="utf-8")
        brakes_path.write_text(json.dumps(brakes), encoding="utf-8")
        bodies_path.write_text(json.dumps(bodies), encoding="utf-8")
        setups_path = self.root / "setups.json"
        setups_path.write_text(json.dumps(setups), encoding="utf-8")
        status.write_text(json.dumps(STATUS), encoding="utf-8")
        extra = {} if manifest is None else {"manifest_path": manifest}
        counts = record_compare.build(path, engines_path, tyres_path, brakes_path, bodies_path, setups_path, self.game,
                                      self.pe,
                                      self.output, revision="0123abcd", engine_counts=engine_counts,
                                      tyre_counts=tyre_counts, status_path=status, body_counts=body_counts, **extra)
        self.assertEqual(counts, {"compared_gearboxes": len(database["records"]),
                                  "compared_engines": len(engines["records"]),
                                  "compared_tyres": len(tyres["records"]),
                                  "compared_brakes": len(brakes["records"]),
                                  "compared_bodies": len(bodies["records"]),
                                  "compared_setups": len(setups["records"])})
        return self.output.read_text(encoding="utf-8")

    def reject(self, fragment, text=None, database=None, engines=None, engine_counts=None, tyres=None,
               tyre_counts=None, brakes=None, bodies=None, body_counts=None, manifest=None, setups=None):
        if database is None:
            database = self.database(text)
        with self.assertRaises(ValueError) as caught:
            self.build(database, engines, engine_counts, tyres, tyre_counts, brakes, bodies, body_counts, manifest,
                       setups)
        self.assertIn(fragment, str(caught.exception))
        self.assertFalse(self.output.exists())


def matrix_of(page):
    start = page.index('<table class="matrix">')
    return page[start:page.index("</table>", start)]


def differences_of(page):
    start = page.index('<h3 id="gearbox-differences">')
    return page[start:page.index("</table>", start)]


class MatrixTests(CompareTestCase):
    def test_one_row_per_gearbox_in_file_order(self):
        rows = re.findall(r'<tr id="compare-gearbox-(\w+)"><td><a href="gearboxes\.html#gearbox-(\w+)">(\w+)</a></td>',
                          matrix_of(self.build()))
        self.assertEqual(rows, [(name, name, name) for name in NAMES])

    def test_columns_follow_the_payload_offset(self):
        header = matrix_of(self.build()).split("</tr>")[0]
        columns = re.findall(r'<th><a href="gearboxes\.html#gearbox-store-(\w+)"><code>(\w+)</code></a><br>'
                             r'<small><code>\+ (0x[0-9a-f]+)</code>, (\w+)<br>([^<]+)</small></th>', header)
        self.assertEqual([tag for tag, *_ in columns], [tag for _, tag, *_ in columns])
        self.assertEqual([tag for tag, *_ in columns], ["CLUTCH_SPEED", "CLUTCH_MAX_POWER", "TORQUE_SHIFT",
                                                        "DRIVE_SPLIT", "TRANSMISSION_TYPE", "DIFF_TYPE", "DRIVE_TYPE",
                                                        "ANTI_WHEELSPIN", "ANTI_WHEELSKID"])
        offsets = [int(offset, 16) for _, _, offset, *_ in columns]
        self.assertEqual(offsets, sorted(offsets))
        self.assertEqual(len(columns), len(GEARBOX_FIELD_STORES))
        for tag, _, offset, width, read in columns:
            with self.subTest(tag=tag):
                store = GEARBOX_FIELD_STORES[tag]["offsets"][offset]
                self.assertEqual(width, store["width"])
                self.assertEqual(read, {"float": "float", "enum": "enum word",
                                        "float_to_byte": "float stored as an integer&#x27;s low byte"}[
                    GEARBOX_FIELD_STORES[tag]["read"]["kind"]])

    def test_cells_show_the_value_as_written_and_link_its_declaration_row(self):
        page = matrix_of(self.build())
        for name in NAMES:
            with self.subTest(name=name):
                row = page[page.index(f'<tr id="compare-gearbox-{name}">'):]
                row = row[:row.index("</tr>")]
                cells = re.findall(r'<td class="num"><a href="gearboxes\.html#gearbox-(\w+)-line-(\d+)" '
                                   r'title="(\w+) line (\d+)">([^<]+)</a></td>', row)
                self.assertEqual([(owner, int(line), written) for owner, line, _, _, written in cells],
                                 [(name, line, written) for line, written in zip(LINES[name], WRITTEN[name],
                                                                                   strict=True)])

    def test_every_gearbox_page_link_names_an_id_on_the_gearbox_page(self):
        database = self.database()
        page = self.build(database)
        engines = self.root / "engines.json"
        gearboxes = self.root / "gearboxes.json"
        evidence, status = self.root / "evidence.json", self.root / "status.json"
        evidence.write_text(json.dumps(EVIDENCE), encoding="utf-8")
        status.write_text(json.dumps(STATUS), encoding="utf-8")
        record_dossier.build(engines, gearboxes, self.pe, self.output.parent, revision="0123abcd",
                             status_path=status, evidence_path=evidence)
        ids = set(Links((self.output.parent / "gearboxes.html").read_text(encoding="utf-8")).ids)
        links = Links(page)
        fragments = [href.removeprefix("gearboxes.html#") for href in links.hrefs
                     if href.startswith("gearboxes.html#")]
        self.assertEqual(len(fragments), len(NAMES) * (1 + len(GEARBOX_FIELD_STORES)) + len(GEARBOX_FIELD_STORES))
        self.assertEqual([fragment for fragment in fragments if fragment not in ids], [])
        self.assertEqual(sum("-line-" in fragment for fragment in fragments), len(NAMES) * len(GEARBOX_FIELD_STORES))
        self.assertEqual(sum(fragment.startswith("gearbox-store-") for fragment in fragments),
                         len(GEARBOX_FIELD_STORES))
        # Links within the page name ids on it.
        self.assertEqual([href for href in links.hrefs if href.startswith("#") and href[1:] not in links.ids], [])
        self.assertEqual(len(links.ids), len(set(links.ids)))


class DifferencesTests(CompareTestCase):
    def test_floats_group_by_number_and_enums_by_word(self):
        database = self.database()
        groups = record_compare.differences(record_compare.check_gearboxes(
            database, (self.game / DATABASES["gearboxes"]).read_bytes()))
        self.assertEqual(list(groups), record_dossier.gearbox_tags())
        shown = {tag: [(group["forms"], group["gearboxes"]) for group in value] for tag, value in groups.items()}
        self.assertEqual(shown["CLUTCH_SPEED"], [(["0.15"], ["RALLY"]), (["0.2", "0.20"], ["ROAD", "TRACK"])])
        self.assertEqual(shown["CLUTCH_MAX_POWER"], [(["2000"], ["ROAD"]), (["3000"], ["TRACK", "RALLY"])])
        self.assertEqual(shown["DRIVE_SPLIT"], [(["0.5"], ["ROAD"]), (["1", "1.0"], ["TRACK", "RALLY"])])
        self.assertEqual(shown["ANTI_WHEELSPIN"], [(["0"], ["RALLY"]), (["1", "1.0"], ["ROAD", "TRACK"])])
        self.assertEqual(shown["TRANSMISSION_TYPE"], [(["MANUAL"], NAMES)])
        # Enum words are compared exactly, so TORSON and torson are two values.
        self.assertEqual(shown["DIFF_TYPE"], [(["QUAIFE"], ["TRACK"]), (["TORSON"], ["ROAD"]), (["torson"], ["RALLY"])])
        self.assertEqual(shown["DRIVE_TYPE"], [(["FRONT_WHEELS"], ["ROAD"]), (["REAR_WHEELS"], ["TRACK", "RALLY"])])

    def test_table_has_one_row_per_tag_with_counts_and_gearboxes(self):
        table = differences_of(self.build())
        rows = dict(re.findall(r'<tr id="differs-(\w+)"><td><code>\w+</code></td>(.*?)</tr>', table))
        self.assertEqual(list(rows), record_dossier.gearbox_tags())
        counts = {tag: int(re.match(r"<td>(\d+)</td>", row).group(1)) for tag, row in rows.items()}
        self.assertEqual(counts, {"CLUTCH_SPEED": 2, "CLUTCH_MAX_POWER": 2, "TORQUE_SHIFT": 2, "DRIVE_SPLIT": 2,
                                  "TRANSMISSION_TYPE": 1, "DIFF_TYPE": 3, "DRIVE_TYPE": 2, "ANTI_WHEELSPIN": 2,
                                  "ANTI_WHEELSKID": 2})
        self.assertIn('<td>by word</td><td><span class="label">same in all 3</span>: <code>MANUAL</code></td>',
                      rows["TRANSMISSION_TYPE"])
        self.assertEqual(sum("same in all" in row for row in rows.values()), 1)
        self.assertIn('<td>by number</td><td><ul><li><code>0.15</code> (1): <a href="#compare-gearbox-RALLY">RALLY</a>'
                      '</li><li><code>0.2</code>, <code>0.20</code> (2): <a href="#compare-gearbox-ROAD">ROAD</a>, '
                      '<a href="#compare-gearbox-TRACK">TRACK</a></li></ul>', rows["CLUTCH_SPEED"])
        self.assertIn("<li><code>TORSON</code> (1): ", rows["DIFF_TYPE"])
        self.assertIn("<li><code>torson</code> (1): ", rows["DIFF_TYPE"])


class PageTests(CompareTestCase):
    def test_identity_scope_notice_and_revision(self):
        page = self.build()
        self.assertEqual(page.count(rights_notice()), 1)
        self.assertLess(page.index("<nav>"), page.index(rights_notice()))
        self.assertLess(page.index(rights_notice()), page.index("<h1>"))
        database = self.database()
        for text in (f'SHA-256 <code>{PE["sha256"]}</code>', f'SHA-256 <code>{database["sha256"]}</code>',
                     "<dt>Producer revision</dt><dd><code>0123abcd</code> (<code>scripts/record_compare.py</code>)",
                     "<dt>Compared</dt><dd>3 gearboxes, 9 fields each; 6 engines, 20 fields each; 3 tyres, 9 scalar "
                     "fields and 5 tables each; 3 brakes, 6 stored values each; 4 bodies, 10 stored values each; 4 setups, 30 "
                     "stored values each</dd>",
                     "claims no units",
                     "<dt>Body database</dt><dd><code>DATA/ASCII/CARS/BODYDATA.DAT</code> SHA-256 <code>"
                     f'{self.bodies()["sha256"]}</code></dd>',
                     "<dt>Brake database</dt><dd><code>DATA/ASCII/CARS/BRAKDATA.DAT</code> SHA-256 <code>"
                     f'{self.brakes()["sha256"]}</code></dd>',
                     "<dt>Tyre database</dt><dd><code>DATA/ASCII/CARS/TYREDATA.DAT</code> SHA-256 <code>"
                     f'{self.tyres()["sha256"]}</code></dd>',
                     "Gearboxes, engines, tyres, brakes, bodies and setups are compared.</p>",
                     '<p>Jump to: <a href="#gearboxes">Gearboxes</a> | <a href="#engines">Engines</a> | '
                     '<a href="#tyres">Tyres</a> | <a href="#brakes">Brakes</a> | <a href="#bodies">Bodies</a> | '
                     '<a href="#setups">Setups</a></p>',
                     "<dt>Setup database</dt><dd><code>DATA/ASCII/CARS/CARSETUP.DAT</code> SHA-256 <code>"
                     f'{self.setups()["sha256"]}</code></dd>',
                     "stores that integer's low byte; this page does not compute it",
                     "No demo gearbox declares <code>:INHERIT_TYPE</code>", "nothing is inherited"):
            self.assertIn(text, page)

    def test_nav_bar(self):
        self.assertIn('<nav>Research: <a href="cars.html">Cars</a> | <a href="engines.html">Engines</a> | <a href="gearboxes.html">Gearboxes</a> | '
                      '<strong>Compare records</strong> | <a href="tyres.html">Tyres</a> | ', self.build())

    def test_no_scripts_or_remote_resources(self):
        page = self.build()
        self.assertNotIn("<script", page.lower())
        self.assertNotRegex(page.replace(rights_notice(), ""), r"https?://")
        self.assertEqual({href for href in Links(page).hrefs
                          if not href.startswith(("#", "gearboxes.html#", "engines.html#", "tyres.html#",
                                                  "brakes.html#", "bodies.html#", "setups.html#"))},
                         {"cars.html", "engines.html", "gearboxes.html", "tyres.html", "brakes.html", "bodies.html", "setups.html", "pcg.html", "routines.html", "questions.html",
                          "questions.html#indigo", "routines.html#asm-copy_setup_record", *NOTICE_LINKS,
                          *(f"routines.html#{label}" for label in TYRE_ACCESSOR_LABELS.values())})


class RefusalTests(CompareTestCase):
    def test_missing_mapped_tag(self):
        self.reject("gearbox 'TRACK' (line 13) does not declare DIFF_TYPE",
                    COMPARE_GEARBOXES.replace(":DIFF_TYPE QUAIFE\n", ""))

    def test_unmapped_tag(self):
        self.reject("gearbox 'ROAD' (line 2) declares tags with no byte-checked store: CAPACITY",
                    COMPARE_GEARBOXES.replace(":ANTI_WHEELSKID 0\n", ":ANTI_WHEELSKID 0\n:CAPACITY 1.5\n", 1))

    def test_inherit_type(self):
        self.reject("gearbox 'TRACK' (line 13) declares :INHERIT_TYPE on line 14; gearbox inheritance is not resolved",
                    COMPARE_GEARBOXES.replace(":TYPE TRACK\n", ":TYPE TRACK\n:INHERIT_TYPE ROAD\n"))

    def test_untagged_line(self):
        self.reject("gearbox 'ROAD' (line 2) has untagged lines (12)",
                    COMPARE_GEARBOXES.replace(":ANTI_WHEELSKID 0\n", ":ANTI_WHEELSKID 0\nINHERIT_TYPE ROAD\n", 1))

    def test_rows(self):
        self.reject("gearbox 'RALLY' (line 24): :CLUTCH_SPEED on line 32 is not a single inline value",
                    COMPARE_GEARBOXES.replace(":CLUTCH_SPEED 0.15\n", ":CLUTCH_SPEED\n0.1 0.2\n"))

    def test_more_than_one_value(self):
        self.reject("gearbox 'RALLY' (line 24): :CLUTCH_SPEED on line 32 is not a single inline value",
                    COMPARE_GEARBOXES.replace(":CLUTCH_SPEED 0.15\n", ":CLUTCH_SPEED 0.15 0.2\n"))

    def test_float_tag_that_is_not_a_number(self):
        for tag in ("CLUTCH_SPEED", "ANTI_WHEELSPIN"):
            with self.subTest(tag=tag):
                text = re.sub(rf":{tag} \S+\n", f":{tag} FAST\n", COMPARE_GEARBOXES, count=1)
                self.reject(f"gearbox 'ROAD' (line 2): :{tag} on line", text)
                self.reject("is read as a float, but 'FAST' is not a number", text)

    def test_enum_tag_may_hold_a_number_word(self):
        # Enum tags are compared as written; only float tags must be numbers.
        page = self.build(self.database(COMPARE_GEARBOXES.replace(":DIFF_TYPE torson\n", ":DIFF_TYPE 3\n")))
        self.assertIn("<li><code>3</code> (1): ", differences_of(page))

    def test_geardata_that_does_not_match_gearboxes_json(self):
        database = self.database()
        write_gearboxes(self.game, COMPARE_GEARBOXES.replace("0.20", "0.2"))
        self.reject("DATA/ASCII/CARS/GEARDATA.DAT does not match gearboxes.json's SHA-256", database=database)

    def test_gearboxes_json_that_disagrees_with_its_line(self):
        database = self.database()
        database["records"][1]["fields"]["CLUTCH_SPEED"]["values"] = [0.25]
        self.reject("gearbox 'TRACK' (line 13): line 14 of DATA/ASCII/CARS/GEARDATA.DAT declares '0.20', but "
                    "gearboxes.json holds 0.25", database=database)
        database = self.database()
        database["records"][1]["fields"]["CLUTCH_SPEED"]["line"] = 15
        self.reject("line 15 of DATA/ASCII/CARS/GEARDATA.DAT is not ':CLUTCH_SPEED <value>'", database=database)
        database = self.database()
        database["records"][1]["fields"]["DRIVE_SPLIT"]["values"] = [1.0]
        self.reject("declares '1', but gearboxes.json holds 1.0", database=database)

    def test_missing_geardata(self):
        database = self.database()
        (self.game / DATABASES["gearboxes"]).unlink()
        with self.assertRaisesRegex(ValueError, "GEARDATA.DAT not found under"):
            self.build(database)
        self.assertFalse(self.output.exists())


def engine_matrix_of(page):
    start = page.index('<table class="matrix engines">')
    return page[start:page.index("</table>", start)]


def engine_row(page, name):
    matrix = engine_matrix_of(page)
    start = matrix.index(f'<tr id="compare-engine-{name}">')
    return matrix[start:matrix.index("</tr>", start)]


def engine_cell(page, name, tag):
    """The matrix cell of engine `name` under `tag`."""
    cells = re.findall(r"<td>(.*?)</td>", engine_row(page, name))[1:]
    return cells[record_dossier.engine_tags().index(tag)]


def engine_differences_of(page):
    start = page.index('<h3 id="engine-differences">')
    return page[start:page.index("</table>", start)]


def recomputed(engines):
    """engines.json with its effective fields and consequences derived again from its (edited) records."""
    return {**engines, "effective_fields": effective_engine_fields(engines["records"]),
            "untagged_inherit_consequences": untagged_inherit_consequences(engines["records"])}


def line_link(name, line, text=None):
    return (f'<a href="engines.html#engine-{name}-line-{line}" title="{name} line {line}">'
            f'{text if text is not None else f"{name} line {line}"}</a>')


class EngineMatrixTests(CompareTestCase):
    def test_one_row_per_engine_in_file_order_and_one_column_per_mapped_tag(self):
        page = self.build()
        matrix = engine_matrix_of(page)
        rows = re.findall(r'<tr id="compare-engine-(\w+)"><td><a href="engines\.html#engine-(\w+)">\w+</a><br>'
                          r"<small>(root|inherits)", matrix)
        self.assertEqual(rows, [(name, name, "root" if name in ("DEFAULT_TRACK", "LONER") else "inherits")
                                for name in ENGINE_NAMES])
        # INDIGO's row names the applied colon-less line and its basis.
        self.assertIn(f'<small>inherits DEFAULT_TRACK through colon-less {line_link("INDIGO", 1410, "line 1410")}, '
                      f"{BASIS}</small></td>", engine_row(page, "INDIGO"))
        header = matrix.split("</tr>")[0]
        columns = re.findall(r'<th><a href="engines\.html#engine-store-(\w+)"><code>(\w+)</code></a>', header)
        self.assertEqual([tag for tag, _ in columns], record_dossier.engine_tags())
        self.assertEqual([tag for tag, _ in columns], [tag for _, tag in columns])
        self.assertEqual(len(columns), len(ENGINE_FIELD_STORES))
        self.assertIn('<th><a href="engines.html#engine-store-TORQUE_ARRAY"><code>TORQUE_ARRAY</code></a><br><small>'
                      "<code>+ 0x3c</code>, dword &times; 18<br>rows</small></th>", header)
        self.assertIn("<code>+ 0x14</code>, byte<br>enum word</small>", header)
        for name in ENGINE_NAMES:
            self.assertEqual(len(re.findall(r"<td>", engine_row(page, name))), 1 + len(ENGINE_FIELD_STORES), name)

    def test_declared_and_inherited_values_link_their_source_line(self):
        page = self.build()
        self.assertEqual(engine_cell(page, "DEFAULT_TRACK", "MAX_RPM"),
                         f'<span class="num">{line_link("DEFAULT_TRACK", 6, "7000.00")}</span><br><small>declared</small>')
        self.assertEqual(engine_cell(page, "CHILD", "CAPACITY"),
                         f'<span class="num">{line_link("CHILD", 15, "6")}</span><br><small>declared</small>')
        # One step: the source record, no path.
        self.assertEqual(engine_cell(page, "CHILD", "LOCATION_TYPE"),
                         f'<span class="num">{line_link("DEFAULT_TRACK", 3, "MID")}</span><br><small>inherited from '
                         '<a href="#compare-engine-DEFAULT_TRACK">DEFAULT_TRACK</a></small>')
        self.assertEqual(engine_cell(page, "GRANDCHILD", "CAPACITY"),
                         f'<span class="num">{line_link("CHILD", 15, "6")}</span><br><small>inherited from '
                         '<a href="#compare-engine-CHILD">CHILD</a></small>')

    def test_two_step_inheritance_shows_the_path(self):
        self.assertEqual(engine_cell(self.build(), "GRANDCHILD", "ASPIRATION_TYPE"),
                         f'<span class="num">{line_link("DEFAULT_TRACK", 5, "NORMAL")}</span><br><small>inherited from '
                         '<a href="#compare-engine-DEFAULT_TRACK">DEFAULT_TRACK</a>, path GRANDCHILD &rarr; CHILD '
                         "&rarr; DEFAULT_TRACK</small>")

    def test_inherited_torque_table_names_the_max_rpm_it_was_parsed_with(self):
        page = self.build()
        # CHILD declares MAX_RPM 8000 after its INHERIT_TYPE, but the table it inherits was parsed with
        # DEFAULT_TRACK's MAX_RPM on line 6.
        self.assertEqual(engine_cell(page, "CHILD", "MAX_RPM"),
                         f'<span class="num">{line_link("CHILD", 16, "8000")}</span><br><small>declared</small>')
        self.assertEqual(engine_cell(page, "CHILD", "TORQUE_ARRAY"),
                         f'{line_link("DEFAULT_TRACK", 8)}, <a href="engines.html#engine-CHILD-torque-array">3 rows</a>'
                         '<br><small>inherited from <a href="#compare-engine-DEFAULT_TRACK">DEFAULT_TRACK</a>; parsed '
                         f'with <code>MAX_RPM</code> {line_link("DEFAULT_TRACK", 6)}</small>')
        # GRANDCHILD's own table was parsed with the MAX_RPM it inherited from CHILD.
        self.assertEqual(engine_cell(page, "GRANDCHILD", "TORQUE_ARRAY"),
                         f'{line_link("GRANDCHILD", 22)}, <a href="engines.html#engine-GRANDCHILD-torque-array">1 row</a>'
                         f'<br><small>declared; parsed with <code>MAX_RPM</code> {line_link("CHILD", 16)}</small>')
        # A root has no effective TORQUE_ARRAY row on the engine page, so its cell links only the declaration.
        self.assertEqual(engine_cell(page, "DEFAULT_TRACK", "TORQUE_ARRAY"),
                         f'{line_link("DEFAULT_TRACK", 8)}, 3 rows<br><small>declared; parsed with <code>MAX_RPM</code> '
                         f'{line_link("DEFAULT_TRACK", 6)}</small>')
        self.assertNotIn("100.0", engine_matrix_of(page))

    def test_indigo_inherits_through_its_applied_line_with_the_basis(self):
        page = self.build()
        through = f'; through {line_link("INDIGO", 1410)} (no colon), {BASIS}'
        record = next(record for record in self.engines()["records"] if record["type"] == "INDIGO")
        for tag in record_dossier.engine_tags():
            with self.subTest(tag=tag):
                cell = engine_cell(page, "INDIGO", tag)
                self.assertNotIn("unresolved", cell)
                if tag in record["fields"]:
                    self.assertIn("<small>declared", cell)
                    self.assertNotIn("through", cell)
                else:
                    self.assertIn(through, cell)
        self.assertEqual(engine_cell(page, "INDIGO", "CAPACITY"),
                         f'<span class="num">{line_link("DEFAULT_TRACK", 4, "6.0")}</span><br><small>inherited from '
                         f'<a href="#compare-engine-DEFAULT_TRACK">DEFAULT_TRACK</a>{through}</small>')
        # DEFAULT_TRACK declares no FUEL_CUTOFF, so INDIGO gets its zero fill through the line.
        self.assertEqual(engine_cell(page, "INDIGO", "FUEL_CUTOFF"),
                         '<span class="label">zero-filled</span><br><small>no value, path INDIGO &rarr; DEFAULT_TRACK'
                         f"{through}</small>")
        # INDIGO_CHILD inherits through the same line what INDIGO does not declare, and INDIGO's own declarations
        # without it.
        self.assertEqual(engine_cell(page, "INDIGO_CHILD", "CAPACITY"),
                         f'<span class="num">{line_link("DEFAULT_TRACK", 4, "6.0")}</span><br><small>inherited from '
                         '<a href="#compare-engine-DEFAULT_TRACK">DEFAULT_TRACK</a>, path INDIGO_CHILD &rarr; INDIGO '
                         f"&rarr; DEFAULT_TRACK{through}</small>")
        self.assertEqual(engine_cell(page, "INDIGO_CHILD", "ASPIRATION_TYPE"),
                         f'<span class="num">{line_link("INDIGO", 1411, "TURBO")}</span><br><small>inherited from '
                         '<a href="#compare-engine-INDIGO">INDIGO</a></small>')
        self.assertIn(f'parsed with <code>MAX_RPM</code> {line_link("INDIGO", 1412)}',
                      engine_cell(page, "INDIGO_CHILD", "TORQUE_ARRAY"))
        self.assertNotIn("unresolved", engine_row(page, "INDIGO_CHILD"))

    def test_other_colon_less_root_is_unresolved_without_the_indigo_question(self):
        page = self.build()
        unresolved = ('<span class="label">unresolved</span><br><small>no value; depends on '
                      f'{line_link("LONER", 39 + SHIFT)}</small>')
        self.assertEqual(engine_cell(page, "LONER", "CAPACITY"), unresolved)
        # Declared before the line, so applying it would overwrite the declaration.
        self.assertEqual(engine_cell(page, "LONER", "FUEL_CUTOFF"), unresolved)
        # Parsed after the line and before LONER's own MAX_RPM: the row count depends on the line too.
        self.assertEqual(engine_cell(page, "LONER", "TORQUE_ARRAY"),
                         f'{line_link("LONER", 40 + SHIFT)}, 1 row<br><small>declared; parsed with <code>MAX_RPM</code> '
                         f'<span class="label">unresolved</span> (depends on {line_link("LONER", 39 + SHIFT)})</small>')
        self.assertNotIn("questions.html", engine_row(page, "LONER"))

    def test_root_without_a_colon_less_line_shows_its_zero_fill(self):
        page = self.build()
        self.assertEqual(engine_cell(page, "DEFAULT_TRACK", "FUEL_CUTOFF"),
                         '<span class="label">zero-filled</span><br><small>no value</small>')
        self.assertEqual(engine_cell(page, "GRANDCHILD", "FUEL_CUTOFF"),
                         '<span class="label">zero-filled</span><br><small>no value, path GRANDCHILD &rarr; CHILD '
                         "&rarr; DEFAULT_TRACK</small>")

    def test_every_link_names_an_id_on_its_page(self):
        page = self.build()
        engines, gearboxes = self.root / "engines.json", self.root / "gearboxes.json"
        evidence, status = self.root / "evidence.json", self.root / "status.json"
        evidence.write_text(json.dumps(EVIDENCE), encoding="utf-8")
        status.write_text(json.dumps(STATUS), encoding="utf-8")
        record_dossier.build(engines, gearboxes, self.pe, self.output.parent, revision="0123abcd",
                             status_path=status, evidence_path=evidence)
        ids = set(Links((self.output.parent / "engines.html").read_text(encoding="utf-8")).ids)
        links = Links(page)
        fragments = [href.removeprefix("engines.html#") for href in links.hrefs if href.startswith("engines.html#")]
        self.assertEqual([fragment for fragment in fragments if fragment not in ids], [])
        self.assertEqual(sorted({fragment for fragment in fragments if fragment.startswith("engine-store-")}),
                         sorted(f"engine-store-{tag}" for tag in ENGINE_FIELD_STORES))
        self.assertEqual({fragment for fragment in fragments if fragment.endswith("-torque-array")},
                         {"engine-CHILD-torque-array", "engine-GRANDCHILD-torque-array", "engine-INDIGO-torque-array",
                          "engine-INDIGO_CHILD-torque-array"})
        self.assertEqual([href for href in links.hrefs if href.startswith("#") and href[1:] not in links.ids], [])
        self.assertEqual(len(links.ids), len(set(links.ids)))
        self.assertEqual({href for href in links.hrefs if href.startswith("questions.html")}, {"questions.html",
                                                                                                "questions.html#indigo"})


class EngineDifferencesTests(CompareTestCase):
    def differences(self, text=COMPARE_ENGINES):
        engines = self.engines(text)
        return record_compare.engine_differences(record_compare.check_engines(
            engines, (self.game / DATABASES["engines"]).read_bytes()))

    def test_numbers_words_and_tables_group_apart_from_unresolved_cells(self):
        groups = self.differences()
        self.assertEqual(list(groups), record_dossier.engine_tags())
        self.assertEqual(groups["CAPACITY"], {"groups": [{"forms": ["6.0", "6"],
                                                          "engines": ["DEFAULT_TRACK", "CHILD", "GRANDCHILD", "INDIGO",
                                                                      "INDIGO_CHILD"]}],
                                              "zero_filled": [], "unresolved": ["LONER"]})
        self.assertEqual(groups["LOCATION_TYPE"]["groups"], [{"forms": ["MID"], "engines": ["DEFAULT_TRACK", "CHILD", "INDIGO",
                                                                                     "INDIGO_CHILD"]},
                                                             {"forms": ["REAR"], "engines": ["GRANDCHILD"]}])
        self.assertEqual(groups["MAX_RPM"]["groups"],
                         [{"forms": ["5000"], "engines": ["LONER"]},
                          {"forms": ["7000.00", "7000.0"], "engines": ["DEFAULT_TRACK", "INDIGO", "INDIGO_CHILD"]},
                          {"forms": ["8000"], "engines": ["CHILD", "GRANDCHILD"]}])
        self.assertEqual(groups["TORQUE_ARRAY"]["groups"],
                         [{"source": "DEFAULT_TRACK", "source_line": 8, "engines": ["DEFAULT_TRACK", "CHILD"]},
                          {"source": "GRANDCHILD", "source_line": 22, "engines": ["GRANDCHILD"]},
                          {"source": "INDIGO", "source_line": 30 + SHIFT, "engines": ["INDIGO", "INDIGO_CHILD"]},
                          {"source": "LONER", "source_line": 40 + SHIFT, "engines": ["LONER"]}])
        self.assertEqual(groups["FUEL_CUTOFF"], {"groups": [], "zero_filled": ["DEFAULT_TRACK", "CHILD", "GRANDCHILD",
                                                                             "INDIGO", "INDIGO_CHILD"],
                                                 "unresolved": ["LONER"]})

    def test_table_counts_declared_inherited_and_unresolved(self):
        page = self.build()
        table = engine_differences_of(page)
        rows = dict(re.findall(r'<tr id="differs-engine-(\w+)">(.*?)</tr>', table))
        self.assertEqual(list(rows), record_dossier.engine_tags())
        self.assertIn("<td>1, by number</td><td><ul><li><code>6.0</code>, <code>6</code> (5): ", rows["CAPACITY"])
        self.assertIn("<td>4 inheriting: 1 declared, 3 inherited<br>unresolved: 1: "
                      '<a href="#compare-engine-LONER">LONER</a></td>', rows["CAPACITY"])
        self.assertIn("<td>4, by record and line</td><td><ul><li>"
                      f'{line_link("DEFAULT_TRACK", 8)} (2): <a href="#compare-engine-DEFAULT_TRACK">', rows["TORQUE_ARRAY"])
        self.assertIn("<td>4 inheriting: 2 declared, 2 inherited<br>unresolved: 0</td>", rows["TORQUE_ARRAY"])
        self.assertIn('<li><span class="label">zero-filled</span>, no value (5): ', rows["FUEL_CUTOFF"])
        self.assertIn("<td>0, by number</td>", rows["FUEL_CUTOFF"])
        # The counts per tag are the inheriting engines' effective statuses.
        counts = engine_field_counts(self.engines()["effective_fields"])
        for tag, row in rows.items():
            shown = re.search(r"inheriting: (.*?)<br>", row).group(1)
            self.assertEqual(shown, ", ".join(f'{counts[tag][status]} {status.replace("not declared (zero-filled)", "zero-filled")}'
                                              for status in ("declared", "inherited", "not declared (zero-filled)")
                                              if status in counts[tag]), tag)
        self.assertIn("is not the demo's, so these counts are not checked against <code>ENGINE_FIELD_COUNTS</code>",
                      page)

    def test_one_value_held_by_every_engine_is_same_in_all(self):
        # LONER's colon-less line gets its colon, and LONER drops the declaration the copy would overwrite.
        text = COMPARE_ENGINES.replace(":FUEL_CUTOFF 0.5\n", "").replace("\nINHERIT_TYPE CHILD", "\n:INHERIT_TYPE CHILD")
        page = self.build(engines=self.engines(text))
        rows = dict(re.findall(r'<tr id="differs-engine-(\w+)">(.*?)</tr>', engine_differences_of(page)))
        self.assertIn('<td>1, by number</td><td><span class="label">same in all 6</span>: <code>6.0</code>, <code>6</code>'
                      "</td>", rows["CAPACITY"])

    def test_counts_checked_against_the_demo_record(self):
        engines = self.engines()
        counts = engine_field_counts(engines["effective_fields"])
        page = self.build(engines=engines, engine_counts=counts)
        self.assertIn("these declared and inherited counts are the ones <code>scripts/text_database.py</code> records "
                      "in <code>ENGINE_FIELD_COUNTS</code>; the page is not written when they differ", page)

    def test_demo_counts_apply_only_to_the_demo_engdata(self):
        manifest = json.loads((REPO_ROOT / "analysis/demo-file-manifest.json").read_text())
        demo = next(item["sha256"] for item in manifest if item["path"] == DATABASES["engines"])
        self.assertIs(record_compare.demo_engine_counts({"source": DATABASES["engines"], "sha256": demo}),
                      ENGINE_FIELD_COUNTS)
        self.assertIsNone(record_compare.demo_engine_counts({"source": DATABASES["engines"], "sha256": "0" * 64}))
        self.assertIsNone(record_compare.demo_engine_counts({"source": DATABASES["gearboxes"], "sha256": demo}))


class EngineRefusalTests(CompareTestCase):
    def reject_engines(self, fragment, text=COMPARE_ENGINES, engines=None, engine_counts=None):
        self.reject(fragment, database=self.database(), engines=self.engines(text) if engines is None else engines,
                    engine_counts=engine_counts)

    def test_engdata_that_does_not_match_engines_json(self):
        engines = self.engines()
        write_database(self.game, "engines", COMPARE_ENGINES.replace("7000.00", "7000.0"))
        self.reject_engines("DATA/ASCII/CARS/ENGDATA.DAT does not match engines.json's SHA-256", engines=engines)

    def test_missing_engdata(self):
        engines = self.engines()
        (self.game / DATABASES["engines"]).unlink()
        with self.assertRaisesRegex(ValueError, "ENGDATA.DAT not found under"):
            self.build(self.database(), engines)
        self.assertFalse(self.output.exists())

    def test_inheriting_engine_without_effective_fields(self):
        engines = self.engines()
        del engines["effective_fields"]["GRANDCHILD"]
        self.reject_engines("engine 'GRANDCHILD' (line 19) declares :INHERIT_TYPE, but engines.json gives it no "
                            "effective_fields", engines=engines)

    def test_effective_fields_that_disagree_with_the_records(self):
        engines = self.engines()
        engines["effective_fields"]["CHILD"]["fields"]["CAPACITY"]["source_line"] = 4
        self.reject_engines("engines.json effective_fields disagrees with the record declarations", engines=engines)

    def test_unmapped_tag(self):
        self.reject_engines("engine 'CHILD' (line 13) declares tags with no byte-checked store: CLUTCH_SPEED",
                            one_line_less(COMPARE_ENGINES.replace(":CAPACITY 6\n", ":CAPACITY 6\n:CLUTCH_SPEED 0.2\n")))

    def test_overwritten_declaration(self):
        self.reject_engines("engine 'CHILD' (line 13) declares :TICKOVER_RPM (line 14) before its :INHERIT_TYPE, which "
                            "overwrites them",
                            one_line_less(COMPARE_ENGINES.replace(":TYPE CHILD\n", ":TYPE CHILD\n:TICKOVER_RPM 900\n")))

    def test_stray_untagged_line(self):
        self.reject_engines("engine 'CHILD' (line 13) has untagged lines (16) other than a root's colon-less "
                            "INHERIT_TYPE line",
                            one_line_less(COMPARE_ENGINES.replace(":CAPACITY 6\n", ":CAPACITY 6\nINHERIT_TYPE INDIGO\n")))

    def test_written_token_that_does_not_parse_to_the_json_value(self):
        engines = self.engines()
        child = next(record for record in engines["records"] if record["type"] == "CHILD")
        child["fields"]["CAPACITY"]["values"] = [6.0]
        self.reject_engines("engine 'CHILD' (line 13): line 15 of DATA/ASCII/CARS/ENGDATA.DAT declares '6', but "
                            "engines.json holds 6.0", engines=recomputed(engines))
        engines = self.engines()
        child = next(record for record in engines["records"] if record["type"] == "CHILD")
        child["fields"]["CAPACITY"]["line"] = 16
        self.reject_engines("line 16 of DATA/ASCII/CARS/ENGDATA.DAT is not ':CAPACITY <value>'", engines=recomputed(engines))
        engines = self.engines()
        child = next(record for record in engines["records"] if record["type"] == "DEFAULT_TRACK")
        child["fields"]["TORQUE_ARRAY"]["line"] = 7
        self.reject_engines("line 7 of DATA/ASCII/CARS/ENGDATA.DAT is not ':TORQUE_ARRAY'", engines=recomputed(engines))

    def test_values_that_are_not_one_inline_value(self):
        self.reject_engines("engine 'CHILD' (line 13): :CAPACITY on line 15 is not a single inline value",
                            COMPARE_ENGINES.replace(":CAPACITY 6\n", ":CAPACITY 6 7\n"))
        self.reject_engines("engine 'CHILD' (line 13): :CAPACITY on line 15 reads no enum word, but 'BIG' is not a number",
                            COMPARE_ENGINES.replace(":CAPACITY 6\n", ":CAPACITY BIG\n"))
        self.reject_engines("engine 'CHILD' (line 13): :TORQUE_ARRAY on line 15 is not a block of rows",
                            COMPARE_ENGINES.replace(":CAPACITY 6\n", ":TORQUE_ARRAY 6\n"))

    def test_counts_that_differ_from_engine_field_counts(self):
        engines = self.engines()
        counts = engine_field_counts(engines["effective_fields"])
        self.reject_engines("The inheriting engines' effective field counts differ from ENGINE_FIELD_COUNTS: CAPACITY "
                            "{'declared': 1, 'inherited': 3}, not {'declared': 2}",
                            engines=engines, engine_counts={**counts, "CAPACITY": {"declared": 2}})
        self.reject_engines("ENGINE_FIELD_COUNTS: LOCATION_TYPE", engines=engines, engine_counts=ENGINE_FIELD_COUNTS)


# The routine each tyre table's accessor is, by its status.json label.
TYRE_ACCESSOR_LABELS = {"LONGITUDINAL_COMBINED_VALUES": "fr3_get_tyre_longitudinal_table",
                        "LATERAL_COMBINED_VALUES": "fr3_get_tyre_lateral_table",
                        "VERTICAL_LOAD": "fr3_get_tyre_vertical_load", "CAMBER_THRUST": "fr3_get_tyre_camber_thrust",
                        "sound_info": "fr3_get_tyre_sound_info"}


def tyre_matrix_of(page):
    start = page.index('<table class="matrix tyres">')
    return page[start:page.index("</table>", start)]


def tyre_cells(page, name):
    """The matrix cells of tyre `name`: {scalar tag or table: cell HTML}."""
    matrix = tyre_matrix_of(page)
    start = matrix.index(f'<tr id="compare-tyre-{name}">')
    cells = re.findall(r"<td>(.*?)</td>", matrix[start:matrix.index("</tr>", start)])[1:]
    columns = [*tyre_dossier.tyre_tags(), *RESOLVED_TYRE_TABLES]
    assert len(cells) == len(columns), cells
    return dict(zip(columns, cells, strict=True))


def tyre_differences_of(page):
    start = page.index('<h3 id="tyre-differences">')
    return page[start:page.index("</table>", start)]


def tyre_line_link(name, line, text):
    return (f'<span class="num"><a href="tyres.html#tyre-{name}-line-{line}" title="{name} line {line}">{text}</a>'
            "</span>")


def tyre_counts(tyres):
    return {"scalars": scalar_counts(tyres["effective_scalars"]), "tables": table_sources(tyres["resolved_tables"])}


class TyreMatrixTests(CompareTestCase):
    def test_one_row_per_tyre_and_scalar_then_table_columns(self):
        page = self.build()
        matrix = tyre_matrix_of(page)
        rows = re.findall(r'<tr id="compare-tyre-(\w+)"><td><a href="tyres\.html#tyre-(\w+)">\w+</a><br><small>(\w+)'
                          "</small></td>", matrix)
        self.assertEqual(rows, [("ROOT", "ROOT", "root"), ("OFFROAD", "OFFROAD", "inherits"),
                                ("CHILD", "CHILD", "inherits")])
        header = matrix.split("</tr>")[0]
        scalars = re.findall(r'<th><a href="tyres\.html#tyre-store-(\w+)"><code>(\w+)</code></a><br><small>(.*?)<br>'
                             r"([^<]+)</small></th>", header)
        self.assertEqual([tag for tag, *_ in scalars], [tag for _, tag, *_ in scalars])
        self.assertEqual([tag for tag, *_ in scalars], tyre_dossier.tyre_tags())
        self.assertEqual(len(scalars), len(TYRE_SCALAR_STORES))
        lowest = [min(int(offset, 16) for offset in TYRE_SCALAR_STORES[tag]["offsets"]) for tag, *_ in scalars]
        self.assertEqual(lowest, sorted(lowest))
        for tag, _, offsets, kind in scalars:
            with self.subTest(tag=tag):
                self.assertEqual(offsets, ", ".join(f"<code>+ {offset}</code>" for offset in TYRE_SCALAR_STORES[tag]["offsets"]))
                self.assertEqual(kind, "float, scaled when stored" if "scaled_by" in TYRE_SCALAR_STORES[tag] else "float")
        tables = re.findall(r"<th><code>(\w+)</code><br><small>record <code>\+ (0x[0-9a-f]+)</code><br>accessor "
                            r'<a href="routines\.html#(\w+)"><code>(0x[0-9a-f]+)</code></a></small></th>', header)
        self.assertEqual([table for table, *_ in tables], list(RESOLVED_TYRE_TABLES))
        for table, offset, label, accessor in tables:
            with self.subTest(table=table):
                self.assertEqual(label, TYRE_ACCESSOR_LABELS[table])
                self.assertEqual({"accessor": accessor, "record_offset": offset},
                                 record_compare.TYRE_TABLE_ACCESSORS[table])

    def test_scalar_cells_show_the_effective_value_as_written_and_its_source(self):
        page = self.build()
        root, offroad, child = (tyre_cells(page, name) for name in TYRE_NAMES)
        self.assertEqual(root["RADIUS"], f'{tyre_line_link("ROOT", 3, "0.5")}<br><small>declared</small>')
        self.assertEqual(offroad["WIDTH"], f'{tyre_line_link("OFFROAD", 24, "0.250")}<br><small>declared</small>')
        self.assertEqual(child["WIDTH"], f'{tyre_line_link("OFFROAD", 24, "0.250")}<br><small>inherited from '
                                         '<a href="#compare-tyre-OFFROAD">OFFROAD</a></small>')
        self.assertEqual(child["ROAD_MAGIC_GRIP_NUMBER"], f'{tyre_line_link("CHILD", 32, "1")}<br><small>declared</small>')
        self.assertEqual(offroad["ROAD_MAGIC_GRIP_NUMBER"], f'{tyre_line_link("ROOT", 6, "1.0")}<br><small>inherited '
                                                            'from <a href="#compare-tyre-ROOT">ROOT</a></small>')
        # Not declared by ROOT, so the root's own cell is zero-filled.
        self.assertEqual(root["OFFROAD_MAGIC_GRIP_NUMBER"], f'<span class="label">{ZERO_FILLED}</span><br><small>no value'
                                                            "</small>")

    def test_multi_step_paths_are_shown(self):
        child = tyre_cells(self.build(), "CHILD")
        self.assertEqual(child["TYRE_GRIP_DEPTH"], f'{tyre_line_link("ROOT", 5, "0.100")}<br><small>inherited from '
                                                   '<a href="#compare-tyre-ROOT">ROOT</a>, path CHILD &rarr; OFFROAD '
                                                   "&rarr; ROOT</small>")
        self.assertEqual(child["LONGITUDINAL_COMBINED_VALUES"],
                         '<a href="tyres.html#tyre-CHILD-LONGITUDINAL_COMBINED_VALUES" title="CHILD Longitudinal">ROOT</a>'
                         "<br><small>inherited, path CHILD &rarr; OFFROAD &rarr; ROOT</small>")
        self.assertEqual(child["VERTICAL_LOAD"], '<a href="tyres.html#tyre-CHILD-VERTICAL_LOAD" title="CHILD Vertical '
                                                 'load">OFFROAD</a><br><small>inherited</small>')
        self.assertEqual(tyre_cells(self.build(), "ROOT")["sound_info"],
                         '<a href="tyres.html#tyre-ROOT-sound_info" title="ROOT Sound info">ROOT</a><br><small>own table'
                         "</small>")

    def test_zero_filled_cells_have_no_value(self):
        page = self.build()
        for name in TYRE_NAMES:
            with self.subTest(name=name):
                cell = tyre_cells(page, name)["MASS"]
                self.assertTrue(cell.startswith(f'<span class="label">{ZERO_FILLED}</span><br><small>no value'), cell)
                self.assertNotIn("<a ", cell)
        self.assertEqual(tyre_cells(page, "CHILD")["MASS"], f'<span class="label">{ZERO_FILLED}</span><br><small>no '
                                                            "value, path CHILD &rarr; OFFROAD &rarr; ROOT</small>")

    def test_unmapped_declaration_is_listed_without_a_column(self):
        page = self.build()
        self.assertNotIn("LOCATION_TYPE", tyre_matrix_of(page))
        self.assertIn('<div class="unresolved" id="tyre-unmapped"><p><span class="label">unmapped</span>: no '
                      'byte-checked store is known for <a href="tyres.html#tyre-CHILD-line-33" title="CHILD line 33">'
                      "CHILD line 33</a> (<code>:LOCATION_TYPE</code>), so these get no column and no value.</p></div>",
                      page)
        page = self.build(tyres=self.tyres(COMPARE_TYRES.replace(":LOCATION_TYPE REAR\n", "")))
        self.assertNotIn("unmapped", page[page.index('<h2 id="tyres">'):])
        # tyres.json has no unmapped list for a root, which inherits nothing; its unmapped declarations are listed too.
        page = self.build(tyres=self.tyres(COMPARE_TYRES.replace(":ROAD_MAGIC_GRIP_NUMBER 1.0\n",
                                                                 ":ROAD_MAGIC_GRIP_NUMBER 1.0\n:LOCATION_TYPE FRONT\n")))
        self.assertIn('known for <a href="tyres.html#tyre-ROOT-line-7" title="ROOT line 7">ROOT line 7</a> '
                      '(<code>:LOCATION_TYPE</code>), <a href="tyres.html#tyre-CHILD-line-34"', page)

    def test_overwritten_declaration_is_listed_without_a_cell(self):
        page = self.build(tyres=self.tyres(COMPARE_TYRES.replace(":TYPE CHILD\n", ":TYPE CHILD\n:MASS 12.5\n")))
        self.assertIn("<p>Declared before <code>INHERIT_TYPE</code> and overwritten by the scalar copy, so shown in no "
                      'cell: <a href="tyres.html#tyre-CHILD-line-30" title="CHILD line 30">CHILD line 30</a> '
                      "(<code>:MASS</code>).</p>", page)
        self.assertIn(f'<span class="label">{ZERO_FILLED}</span>', tyre_cells(page, "CHILD")["MASS"])

    def test_every_link_names_an_id_on_its_page(self):
        tyres = self.tyres()
        page = self.build(tyres=tyres)
        tyres_page = self.root / "tyres.html"
        evidence, status = self.root / "evidence.json", self.root / "status.json"
        evidence.write_text(json.dumps(EVIDENCE), encoding="utf-8")
        tyre_dossier.build(self.root / "tyres.json", evidence, self.pe, tyres_page, revision="0123abcd",
                           status_path=status)
        ids = set(Links(tyres_page.read_text(encoding="utf-8")).ids)
        links = Links(page)
        fragments = [href.removeprefix("tyres.html#") for href in links.hrefs if href.startswith("tyres.html#")]
        self.assertTrue(fragments)
        self.assertEqual(sorted({fragment for fragment in fragments if fragment not in ids}), [])
        stores = {fragment for fragment in fragments if fragment.startswith("tyre-store-")}
        self.assertEqual(stores, {f"tyre-store-{tag}" for tag in TYRE_SCALAR_STORES})
        for name in TYRE_NAMES:
            for table in RESOLVED_TYRE_TABLES:
                self.assertIn(f"tyre-{name}-{table}", fragments)
        labels = {item["label"] for item in STATUS}
        # The setup section's scope links the setup record copy's file section, not a labelled routine.
        routines = [href.removeprefix("routines.html#") for href in links.hrefs if href.startswith("routines.html#")
                    and href != "routines.html#asm-copy_setup_record"]
        self.assertEqual(sorted(set(routines)), sorted(TYRE_ACCESSOR_LABELS.values()))
        self.assertTrue(set(routines) <= labels)
        self.assertEqual([href for href in links.hrefs if href.startswith("#") and href[1:] not in links.ids], [])
        self.assertEqual(len(links.ids), len(set(links.ids)))

    def test_scope_states_the_grip_scale_and_no_physics(self):
        page = self.build()
        section = page[page.index('<h2 id="tyres">'):]
        self.assertIn("Values are declarations as written, not physical quantities: this page claims no units, no "
                      "meaning for the compounds and no physics.", section)
        self.assertIn("by the global float at <code>0x00597484</code> when it stores them; that scale is not applied "
                      "here.", section)


class TyreDifferencesTests(CompareTestCase):
    def differences(self, text=COMPARE_TYRES):
        tyres = self.tyres(text)
        checked = record_compare.check_tyres(tyres, (self.game / DATABASES["tyres"]).read_bytes())
        return record_compare.tyre_differences(checked["tyres"])

    def test_written_forms_group_by_number(self):
        found = self.differences()
        scalars = found["scalars"]
        self.assertEqual(list(scalars), tyre_dossier.tyre_tags())
        self.assertEqual(scalars["WIDTH"], {"groups": [{"forms": ["0.25", "0.250"], "tyres": TYRE_NAMES}],
                                            "zero_filled": []})
        self.assertEqual(scalars["RADIUS"], {"groups": [{"forms": ["0.5", "0.50"], "tyres": TYRE_NAMES}],
                                             "zero_filled": []})
        self.assertEqual(scalars["ROAD_MAGIC_GRIP_NUMBER"]["groups"], [{"forms": ["1.0", "1"], "tyres": TYRE_NAMES}])
        self.assertEqual(scalars["OFFROAD_MAGIC_GRIP_NUMBER"], {"groups": [{"forms": ["40"], "tyres": ["OFFROAD", "CHILD"]}],
                                                                "zero_filled": ["ROOT"]})
        self.assertEqual(scalars["MASS"], {"groups": [], "zero_filled": TYRE_NAMES})
        self.assertEqual(found["tables"]["VERTICAL_LOAD"],
                         [{"source": "ROOT", "source_line": 11, "tyres": ["ROOT"]},
                          {"source": "OFFROAD", "source_line": 26, "tyres": ["OFFROAD", "CHILD"]}])
        self.assertEqual(found["tables"]["LONGITUDINAL_COMBINED_VALUES"],
                         [{"source": "ROOT", "source_line": 7, "tyres": TYRE_NAMES}])

    def test_table_rows_counts_and_same_in_all(self):
        page = self.build()
        # Long record names may break anywhere in this table, so that it fits a phone's width.
        self.assertIn('<table class="tyre-differences">', tyre_differences_of(page))
        self.assertIn("table.tyre-differences td { overflow-wrap: anywhere; }", page)
        rows = dict(re.findall(r'<tr id="differs-tyre-(\w+)">(.*?)</tr>', tyre_differences_of(page)))
        self.assertEqual(list(rows), [*tyre_dossier.tyre_tags(), *RESOLVED_TYRE_TABLES])
        self.assertIn('<td>1, by number</td><td><span class="label">same in all 3</span>: <code>0.25</code>, '
                      "<code>0.250</code></td><td>2 inheriting: 1 declared, 1 inherited</td>", rows["WIDTH"])
        self.assertIn('<td>0, by number</td><td><ul><li><span class="label">not declared (zero-filled)</span>, no value '
                      '(3): <a href="#compare-tyre-ROOT">ROOT</a>', rows["MASS"])
        self.assertIn("<td>2 inheriting: 2 zero-filled</td>", rows["MASS"])
        self.assertIn('<td>1, by source record</td><td><span class="label">same in all 3</span>: <a href="tyres.html#'
                      'tyre-ROOT-LATERAL_COMBINED_VALUES" title="ROOT line 9">ROOT</a> line 9</td><td>all 3: 3 ROOT</td>',
                      rows["LATERAL_COMBINED_VALUES"])
        self.assertIn('<td>2, by source record</td><td><ul><li><a href="tyres.html#tyre-ROOT-VERTICAL_LOAD" title="ROOT '
                      'line 11">ROOT</a> line 11 (1): <a href="#compare-tyre-ROOT">ROOT</a></li><li>', rows["VERTICAL_LOAD"])
        self.assertIn("<td>all 3: 1 ROOT, 2 OFFROAD</td>", rows["VERTICAL_LOAD"])
        counts = scalar_counts(self.tyres()["effective_scalars"])
        for tag in tyre_dossier.tyre_tags():
            shown = re.search(r"<td>2 inheriting: (.*?)</td>", rows[tag]).group(1)
            self.assertEqual(shown, ", ".join(f'{counts[tag][status]} {status.replace(ZERO_FILLED, "zero-filled")}'
                                              for status in ("declared", "inherited", ZERO_FILLED)
                                              if status in counts[tag]), tag)

    def test_counts_checked_only_for_the_demo_tyredata(self):
        page = self.build()
        self.assertIn("This <code>TYREDATA.DAT</code> is not the demo's, so these counts are not checked against "
                      "<code>TYRE_SCALAR_COUNTS</code> or <code>TYRE_TABLE_SOURCES</code>.", page)
        tyres = self.tyres()
        page = self.build(tyres=tyres, tyre_counts=tyre_counts(tyres))
        self.assertIn("the table source counts the ones in <code>TYRE_TABLE_SOURCES</code>; the page is not written "
                      "when they differ.", page)
        manifest = json.loads((REPO_ROOT / "analysis/demo-file-manifest.json").read_text())
        demo = next(item["sha256"] for item in manifest if item["path"] == DATABASES["tyres"])
        self.assertIs(record_compare.demo_tyre_counts({"source": DATABASES["tyres"], "sha256": demo}),
                      record_compare.TYRE_COUNTS)
        self.assertIsNone(record_compare.demo_tyre_counts({"source": DATABASES["tyres"], "sha256": "0" * 64}))
        self.assertIsNone(record_compare.demo_tyre_counts({"source": DATABASES["engines"], "sha256": demo}))


class TyreRefusalTests(CompareTestCase):
    def reject_tyres(self, fragment, text=COMPARE_TYRES, tyres=None, tyre_counts=None):
        self.reject(fragment, database=self.database(), engines=self.engines(),
                    tyres=self.tyres(text) if tyres is None else tyres, tyre_counts=tyre_counts)

    def test_tyredata_that_does_not_match_tyres_json(self):
        tyres = self.tyres()
        write_database(self.game, "tyres", COMPARE_TYRES.replace("0.250", "0.25"))
        self.reject_tyres("DATA/ASCII/CARS/TYREDATA.DAT does not match tyres.json's SHA-256", tyres=tyres)

    def test_missing_tyredata(self):
        tyres = self.tyres()
        (self.game / DATABASES["tyres"]).unlink()
        with self.assertRaisesRegex(ValueError, "TYREDATA.DAT not found under"):
            self.build(self.database(), self.engines(), tyres=tyres)
        self.assertFalse(self.output.exists())

    def test_unmapped_declaration_tyres_json_does_not_list(self):
        tyres = self.tyres()
        tyres["effective_scalars"]["CHILD"]["unmapped"] = []
        self.reject_tyres("tyre 'CHILD' (line 29) declares :LOCATION_TYPE on line 33, which has no byte-checked store, "
                          "and tyres.json does not list it as unmapped", tyres=tyres)

    def test_derived_fields_that_differ_from_text_database(self):
        tyres = self.tyres()
        tyres["effective_scalars"]["CHILD"]["fields"]["WIDTH"]["source_line"] = 4
        self.reject_tyres("tyres.json effective_scalars disagrees with the record declarations", tyres=tyres)
        tyres = self.tyres()
        tyres["table_provenance"]["CHILD"]["VERTICAL_LOAD"]["source_line"] = 27
        self.reject_tyres("tyres.json table_provenance disagrees with what scripts/text_database.py derives", tyres=tyres)
        tyres = self.tyres()
        tyres["resolved_tables"]["CHILD"]["VERTICAL_LOAD"] = "ROOT"
        tyres["table_provenance"]["CHILD"]["VERTICAL_LOAD"]["source"] = "ROOT"
        self.reject_tyres("tyres.json resolved_tables disagrees with INHERIT_TYPE resolved", tyres=tyres)

    def test_written_token_that_does_not_parse_to_the_json_value(self):
        tyres = self.tyres()
        tyres["records"][1]["fields"]["WIDTH"]["values"] = [0.3]
        self.reject_tyres("tyre 'OFFROAD' (line 22): line 24 of DATA/ASCII/CARS/TYREDATA.DAT declares '0.250', but "
                          "tyres.json holds 0.3", tyres=tyres)
        tyres = self.tyres()
        tyres["records"][2]["fields"]["ROAD_MAGIC_GRIP_NUMBER"]["values"] = [1.0]
        self.reject_tyres("declares '1', but tyres.json holds 1.0", tyres=tyres)
        tyres = self.tyres()
        tyres["records"][2]["fields"]["RADIUS"]["line"] = 32
        self.reject_tyres("line 32 of DATA/ASCII/CARS/TYREDATA.DAT is not ':RADIUS <value>'", tyres=tyres)

    def test_values_that_are_not_one_inline_number(self):
        self.reject_tyres("tyre 'CHILD' (line 29): :RADIUS on line 31 is not a single inline value",
                          COMPARE_TYRES.replace(":RADIUS 0.50\n", ":RADIUS 0.5 0.6\n"))
        self.reject_tyres("tyre 'CHILD' (line 29): :RADIUS on line 31 is stored as a float, but 'BIG' is not a number",
                          COMPARE_TYRES.replace(":RADIUS 0.50\n", ":RADIUS BIG\n"))

    def test_counts_that_differ_from_the_demo_record(self):
        tyres = self.tyres()
        counts = tyre_counts(tyres)
        self.reject_tyres("The inheriting tyres' effective scalar counts differ from TYRE_SCALAR_COUNTS: WIDTH "
                          "{'declared': 1, 'inherited': 1}, not {'declared': 2}", tyres=tyres,
                          tyre_counts={**counts, "scalars": {**counts["scalars"], "WIDTH": {"declared": 2}}})
        self.reject_tyres("The tyres' table source counts differ from TYRE_TABLE_SOURCES: VERTICAL_LOAD "
                          "{'ROOT': 1, 'OFFROAD': 2}, not {'ROOT': 3}", tyres=tyres,
                          tyre_counts={**counts, "tables": {**counts["tables"], "VERTICAL_LOAD": {"ROOT": 3}}})
        self.reject_tyres("TYRE_SCALAR_COUNTS: ROAD_MAGIC_GRIP_NUMBER", tyres=tyres, tyre_counts=record_compare.TYRE_COUNTS)


# TRACK inherits ROAD, which no demo brake does.
INHERITING_BRAKES = COMPARE_BRAKES.replace(":TYPE TRACK\n", ":TYPE TRACK\n:INHERIT_TYPE ROAD\n")


def brake_matrix_of(page):
    start = page.index('<table class="matrix brakes">')
    return page[start:page.index("</table>", start)]


def brake_differences_of(page):
    start = page.index('<h3 id="brake-differences">')
    return page[start:page.index("</table>", start)]


class BrakeMatrixTests(CompareTestCase):
    def test_one_row_per_brake_in_file_order(self):
        rows = re.findall(r'<tr id="compare-brake-(\w+)"><td><a href="brakes\.html#brake-(\w+)">(\w+)</a></td>',
                          brake_matrix_of(self.build()))
        self.assertEqual(rows, [(name, name, name) for name in BRAKE_NAMES])

    def test_one_column_per_stored_offset_in_payload_order(self):
        header = brake_matrix_of(self.build()).split("</tr>")[0]
        columns = re.findall(r'<th><a href="brakes\.html#brake-store-(\w+)"><code>(\w+)</code></a><br>'
                             r'<small>([^<]+)<br><code>\+ (0x[0-9a-f]+)</code>, (\w+)<br>float</small></th>', header)
        self.assertEqual([(tag, offset, position) for tag, _, position, offset, _ in columns], BRAKE_COLUMNS)
        self.assertEqual([tag for tag, *_ in columns], [tag for _, tag, *_ in columns])
        self.assertEqual([offset for *_, offset, _ in columns], ["0x14", "0x1c", "0x20", "0x28", "0x2c", "0x30"])
        self.assertEqual(len(columns), sum(len(entry["offsets"]) for entry in BRAKE_FIELD_STORES.values()))
        for tag, _, _, offset, width in columns:
            with self.subTest(tag=tag, offset=offset):
                self.assertEqual(width, BRAKE_FIELD_STORES[tag]["offsets"][offset]["width"])

    def test_cells_show_the_value_as_written_and_link_its_declaration_row(self):
        page = brake_matrix_of(self.build())
        for name in BRAKE_NAMES:
            with self.subTest(name=name):
                row = page[page.index(f'<tr id="compare-brake-{name}">'):]
                row = row[:row.index("</tr>")]
                cells = re.findall(r'<td class="num"><a href="brakes\.html#brake-(\w+)-line-(\d+)" '
                                   r'title="(\w+) line (\d+)">([^<]+)</a></td>', row)
                self.assertEqual([(owner, int(line), title, int(title_line), written)
                                  for owner, line, title, title_line, written in cells],
                                 [(name, line, name, line, written)
                                  for line, written in zip(BRAKE_LINES[name], BRAKE_WRITTEN[name], strict=True)])

    def test_every_brake_page_link_names_an_id_on_the_brake_page(self):
        brakes = self.brakes()
        page = self.build(brakes=brakes)
        brakes_path = self.root / "brakes.json"
        brake_dossier.build(brakes_path, self.pe, self.output.parent / brake_dossier.PAGE, revision="0123abcd")
        ids = set(Links((self.output.parent / brake_dossier.PAGE).read_text(encoding="utf-8")).ids)
        links = Links(page)
        fragments = [href.removeprefix("brakes.html#") for href in links.hrefs if href.startswith("brakes.html#")]
        columns = len(BRAKE_COLUMNS)
        self.assertEqual(len(fragments), len(BRAKE_NAMES) * (1 + columns) + columns)
        self.assertEqual([fragment for fragment in fragments if fragment not in ids], [])
        self.assertEqual(sum("-line-" in fragment for fragment in fragments), len(BRAKE_NAMES) * columns)
        self.assertEqual(sum(fragment.startswith("brake-store-") for fragment in fragments), columns)
        self.assertEqual([href for href in links.hrefs if href.startswith("#") and href[1:] not in links.ids], [])
        self.assertEqual(len(links.ids), len(set(links.ids)))

    def test_section_follows_tyres_and_sits_in_a_scrolling_wrapper(self):
        page = self.build()
        self.assertLess(page.index('<h2 id="tyres">'), page.index('<h2 id="brakes">'))
        self.assertIn('<div class="wide"><table class="matrix brakes">', page)
        brakes = page[page.index('<h2 id="brakes">'):]
        for text in ("claims no units, no physics, no brake balance and no front or rear reading",
                     "No brake here declares <code>:INHERIT_TYPE</code>"):
            self.assertIn(text, brakes)

    def test_other_sections_are_unchanged_by_the_brakes(self):
        # Two different BRAKDATA.DAT files change only the shared header and the brake section.
        first = self.build()
        other = COMPARE_BRAKES.replace(":TYPE TRACK_STRONG", ":TYPE SPARE").replace("0.3000", "0.31")
        second = self.build(brakes=self.brakes(other))
        start, end = first.index('<h2 id="gearboxes">'), first.index('<h2 id="brakes">')
        self.assertEqual(second[second.index('<h2 id="gearboxes">'):second.index('<h2 id="brakes">')],
                         first[start:end])
        self.assertNotEqual(second[end:], first[end:])


class BrakeDifferencesTests(CompareTestCase):
    def test_values_group_by_number_with_each_spelling(self):
        brakes = record_compare.check_brakes(self.brakes(), (self.game / DATABASES["brakes"]).read_bytes())
        groups = record_compare.brake_differences(brakes)
        self.assertEqual(list(groups), [offset for _, offset, _ in BRAKE_COLUMNS])
        shown = {offset: [(group["forms"], group["brakes"]) for group in value] for offset, value in groups.items()}
        self.assertEqual(shown["0x14"], [(["5.0", "5"], BRAKE_NAMES)])
        self.assertEqual(shown["0x1c"], [(["0.22"], ["TRACK", "TRACK_STRONG"]), (["0.24"], ["ROAD"])])
        self.assertEqual(shown["0x20"], [(["0.22"], ["TRACK_STRONG"]), (["0.24"], ["ROAD"]), (["0.3000"], ["TRACK"])])
        self.assertEqual(shown["0x28"], [(["400.00"], ["ROAD"]), (["500.00", "500"], ["TRACK", "TRACK_STRONG"])])
        self.assertEqual(shown["0x2c"], [(["6000.00", "6000.0"], ["ROAD", "TRACK"]), (["7000.00"], ["TRACK_STRONG"])])
        self.assertEqual(shown["0x30"], [(["0000.0", "0.0"], ["TRACK", "TRACK_STRONG"]), (["11000.0"], ["ROAD"])])

    def test_table_has_one_row_per_stored_value(self):
        table = brake_differences_of(self.build())
        rows = re.findall(r'<tr id="differs-brake-(\w+)-(0x[0-9a-f]+)"><td><code>[\w<>]+</code><br><small>([^,]+), '
                          r'<code>\+ (0x[0-9a-f]+)</code></small></td><td>(\d+), by number</td><td>(.*?)</td></tr>',
                          table)
        self.assertEqual([(tag, offset, position) for tag, offset, position, *_ in rows], BRAKE_COLUMNS)
        self.assertEqual([offset for _, offset, _, shown, *_ in rows], [shown for _, _, _, shown, *_ in rows])
        self.assertEqual([int(count) for *_, count, _ in rows], [1, 2, 3, 2, 2, 2])
        values = {offset: shown for _, offset, *_, shown in rows}
        self.assertEqual(values["0x14"], '<span class="label">same in all 3</span>: <code>5.0</code>, <code>5</code>')
        self.assertEqual(sum("same in all" in shown for shown in values.values()), 1)
        self.assertIn('<li><code>0000.0</code>, <code>0.0</code> (2): <a href="#compare-brake-TRACK">TRACK</a>, '
                      '<a href="#compare-brake-TRACK_STRONG">TRACK_STRONG</a></li>', values["0x30"])
        self.assertIn('<li><code>0.3000</code> (1): <a href="#compare-brake-TRACK">TRACK</a></li>', values["0x20"])


class BrakeRefusalTests(CompareTestCase):
    def reject_brakes(self, fragment, brakes):
        self.reject(fragment, database=self.database(), brakes=brakes)

    def tampered(self, name, change):
        """brakes.json with `change` applied to brake `name`'s record."""
        brakes = self.brakes()
        change(next(record for record in brakes["records"] if record["type"] == name))
        return brakes

    def test_inherit_type(self):
        self.reject_brakes("brake 'TRACK' (line 8) declares :INHERIT_TYPE on line 9; brake inheritance is not "
                           "resolved on this page", self.brakes(INHERITING_BRAKES))

    def test_untagged_line(self):
        def change(record):
            record["untagged"] = [{"line": 7, "tokens": ["BRAKE_SPEED", "6.0"]}]
        self.reject_brakes("brake 'ROAD' (line 2) has untagged lines (7)", self.tampered("ROAD", change))

    def test_missing_tag(self):
        self.reject_brakes("brake 'TRACK' (line 8) does not declare BRAKE_SPEED",
                           self.brakes(COMPARE_BRAKES.replace(":BRAKE_SPEED 5\n", "")))

    def test_unmapped_tag(self):
        def change(record):
            record["fields"]["CAPACITY"] = {"line": 7, "values": [1.5], "rows": []}
        self.reject_brakes("brake 'ROAD' (line 2) declares tags with no byte-checked store: CAPACITY",
                           self.tampered("ROAD", change))

    def test_wrong_value_count(self):
        def one(record):
            record["fields"]["BRAKE_RADIUS"]["values"] = [0.24]
        self.reject_brakes("brake 'ROAD' (line 2): :BRAKE_RADIUS on line 4 is not 2 inline values",
                           self.tampered("ROAD", one))

        def two(record):
            record["fields"]["BRAKE_SPEED"]["values"] = [5.0, 5.0]
        self.reject_brakes("brake 'ROAD' (line 2): :BRAKE_SPEED on line 3 is not 1 inline value,",
                           self.tampered("ROAD", two))

    def test_rows(self):
        def change(record):
            record["fields"]["BRAKE_RADIUS"]["rows"] = [[0.1, 0.2]]
        self.reject_brakes("brake 'ROAD' (line 2): :BRAKE_RADIUS on line 4 is not 2 inline values",
                           self.tampered("ROAD", change))

    def test_value_that_is_not_a_number(self):
        def change(record):
            record["fields"]["BRAKE_MAX_FORCE"]["values"] = [400.0, "FAST"]
        self.reject_brakes("brake 'ROAD' (line 2): :BRAKE_MAX_FORCE on line 5 is read as a float, but 'FAST' is not a "
                           "number", self.tampered("ROAD", change))

    def test_brakdata_that_does_not_match_brakes_json(self):
        brakes = self.brakes()
        write_brakes(self.game, COMPARE_BRAKES.replace("0.3000", "0.3"))
        self.reject_brakes("DATA/ASCII/CARS/BRAKDATA.DAT does not match brakes.json's SHA-256", brakes)

    def test_written_token_that_disagrees_with_the_json(self):
        def second(record):
            record["fields"]["BRAKE_RADIUS"]["values"] = [0.22, 0.25]
        self.reject_brakes("brake 'TRACK' (line 8): line 11 of DATA/ASCII/CARS/BRAKDATA.DAT declares '0.3000', but "
                           "brakes.json holds 0.25", self.tampered("TRACK", second))

        def kind(record):
            record["fields"]["BRAKE_SPEED"]["values"] = [5.0]
        self.reject_brakes("declares '5', but brakes.json holds 5.0", self.tampered("TRACK", kind))

        def line(record):
            record["fields"]["BRAKE_SPEED"]["line"] = 13
        self.reject_brakes("brake 'TRACK' (line 8): line 13 of DATA/ASCII/CARS/BRAKDATA.DAT is not ':BRAKE_SPEED' and 1 "
                           "value", self.tampered("TRACK", line))

    def test_missing_brakdata(self):
        brakes = self.brakes()
        (self.game / DATABASES["brakes"]).unlink()
        with self.assertRaisesRegex(ValueError, "BRAKDATA.DAT not found under"):
            self.build(brakes=brakes)
        self.assertFalse(self.output.exists())


def body_matrix_of(page):
    start = page.index('<table class="matrix bodies">')
    return page[start:page.index("</table>", start)]


def body_cells(page, name):
    """Body `name`'s matrix cells after its name, as their contents."""
    row = body_matrix_of(page)
    row = row[row.index(f'<tr id="compare-body-{name}">'):]
    return re.findall(r"<td(?: class=\"num\")?>(.*?)</td>", row[:row.index("</tr>")])[1:]


def body_differences_of(page):
    start = page.index('<h3 id="body-differences">')
    return page[start:page.index("</table>", start)]


def body_line_link(name, line, text):
    return f'<a href="bodies.html#body-{name}-line-{line}" title="{name} line {line}">{text}</a>'


def body_value(name, line, text, note):
    return f'<span class="num">{body_line_link(name, line, text)}</span><br><small>{note}</small>'


RECOMPUTED = '<span class="label">recomputed by <code>derive_body_dimensions</code></span>'
ZERO = f'<span class="label">{ZERO_FILLED}</span><br><small>no value'


class BodyMatrixTests(CompareTestCase):
    def test_one_row_per_body_in_file_order_naming_each_parent(self):
        rows = re.findall(r'<tr id="compare-body-(\w+)"><td><a href="bodies\.html#body-(\w+)">(\w+)</a><br>'
                          r"<small>(.*?)</small></td>", body_matrix_of(self.build()))
        self.assertEqual([name for name, *_ in rows], BODY_NAMES)
        self.assertEqual([(owner, text) for _, owner, text, _ in rows], [(name, name) for name in BODY_NAMES])
        kinds = {name: kind for name, *_, kind in rows}
        self.assertEqual(kinds["ROOT"], "root")
        self.assertEqual(kinds["OTHER"], "root")
        self.assertEqual(kinds["GRANDCHILD"], 'inherits <a href="#compare-body-CHILD">CHILD</a>; '
                                              '<a href="bodies.html#body-GRANDCHILD-effective">effective fields</a>')

    def test_ten_value_columns_in_payload_order_then_three_list_counts(self):
        header = body_matrix_of(self.build()).split("</tr>")[0]
        columns = re.findall(r'<th><a href="bodies\.html#body-store-(\w+)"><code>(\w+)</code></a><br>'
                             r"<small>([^<]+)<br><code>\+ (0x[0-9a-f]+)</code>, ([^<]+)<br>([^<]+)</small></th>", header)
        self.assertEqual([(tag, offset, position) for tag, _, position, offset, *_ in columns], BODY_COLUMNS)
        self.assertEqual([tag for tag, *_ in columns], [tag for _, tag, *_ in columns])
        self.assertEqual({(tag, width, kind) for tag, _, _, _, width, kind in columns if tag != "BUMPER_HEIGHT"
                          and tag != "DIMENSIONS"},
                         {("GENERIC_BODY_FLAG", "byte", "integer, low byte"), ("OPEN_TOP", "byte", "integer, low byte"),
                          ("MODEL_CD_FACTOR", "dword", "float"), ("MODEL_DOWNFORCE_FACTOR", "dword", "float"),
                          ("OBJECT_3D_SHAPE", "name (0x14 bytes)", "name")})
        for tag, _, _, offset, width, _ in columns:
            with self.subTest(tag=tag, offset=offset):
                self.assertEqual(width, body_dossier.WIDTH_TEXT[BODY_FIELD_STORES[tag]["offsets"][offset]["width"]])
        self.assertNotIn("0x58", header)
        self.assertEqual(re.findall(r'<th><a href="bodies\.html#body-list-(\w+)"><code>\w+</code></a><br>'
                                    r"<small>elements</small></th>", header), BODY_LISTS)
        self.assertEqual(len(record_compare.body_columns()), 10)

    def test_values_as_written_with_their_source_and_path(self):
        page = self.build()
        self.assertEqual(body_cells(page, "OTHER")[:7], [
            f"{ZERO}</small>", body_value("OTHER", 19, "1", "declared"), body_value("OTHER", 20, "0.420", "declared"),
            body_value("OTHER", 20, "0.5", "declared"), body_value("OTHER", 21, "0.420", "declared"),
            body_value("OTHER", 22, "2", "declared"), body_value("OTHER", 23, "1.0", "declared")])
        self.assertEqual(body_cells(page, "OTHER")[9], body_value("OTHER", 24, "ROOTSHAPE", "declared"))
        # BUMPER_HEIGHT's first value is shown without the comma that separates it from the second.
        self.assertEqual(body_cells(page, "ROOT")[2:6], [
            body_value("ROOT", 10, "0.42", "declared"), body_value("ROOT", 10, "0.42", "declared"),
            body_value("ROOT", 11, "0.42", "declared"), f"{ZERO}</small>"])
        root = '<a href="#compare-body-ROOT">ROOT</a>'
        grandchild = body_cells(page, "GRANDCHILD")
        self.assertEqual(grandchild[0], f"{ZERO}; the copy never writes it</small>")
        self.assertEqual(grandchild[1], body_value("ROOT", 4, "0", f"inherited from {root}, path GRANDCHILD &rarr; "
                                                                    "CHILD &rarr; ROOT"))
        self.assertEqual(grandchild[4], body_value("GRANDCHILD", 35, "0.4200", "declared"))
        self.assertEqual(grandchild[5], body_value("CHILD", 30, "2.00",
                                                   'inherited from <a href="#compare-body-CHILD">CHILD</a>'))
        self.assertEqual(grandchild[9], body_value("GRANDCHILD", 34, "GRANDSHAPE", "declared"))
        self.assertEqual(body_cells(page, "CHILD")[4], body_value("ROOT", 11, "0.42", f"inherited from {root}"))

    def test_recomputed_dimensions_show_the_declaration_and_the_stored_values(self):
        bodies = self.bodies()
        page = self.build(bodies=bodies)
        field = next(record for record in bodies["records"] if record["type"] == "ROOT")["fields"]["DIMENSIONS"]
        self.assertEqual(field["derived"], [1.0, 1.0, 2.75])
        self.assertEqual(field["derived_bits"], ["0x3f800000", "0x3f800000", "0x40300000"])
        declared = f'<span class="num">{body_line_link("ROOT", 8, "0.0")}</span>'
        for name, note in (("ROOT", "declared"), ("CHILD", 'inherited from <a href="#compare-body-ROOT">ROOT</a>'),
                           ("GRANDCHILD", 'inherited from <a href="#compare-body-ROOT">ROOT</a>, path GRANDCHILD '
                                          "&rarr; CHILD &rarr; ROOT")):
            with self.subTest(name=name):
                self.assertEqual(body_cells(page, name)[6:9], [
                    f'<span class="num">{value}</span> (<code>{bits}</code>)<br><small>{RECOMPUTED}; declared '
                    f"{declared}; {note}</small>" for value, bits in zip(field["derived"], field["derived_bits"],
                                                                         strict=True)])
        # The same values and bits, in the same wording, as the body page shows them.
        body_dossier.build(self.root / "bodies.json", self.pe, self.output.parent / body_dossier.PAGE,
                           revision="0123abcd", game_dir=self.game)
        shown = (self.output.parent / body_dossier.PAGE).read_text(encoding="utf-8")
        self.assertIn('<span class="num">1.0</span> (<code>0x3f800000</code>), <span class="num">1.0</span> (<code>'
                      '0x3f800000</code>), <span class="num">2.75</span> (<code>0x40300000</code>)', shown)
        self.assertIn(RECOMPUTED, shown)

    def test_list_counts_link_the_element_tables(self):
        page = self.build()
        counts = {name: re.findall(r'<a href="bodies\.html#body-(\w+)-list-(\w+)">(\d+)</a>', "".join(
            body_cells(page, name)[10:])) for name in BODY_NAMES}
        self.assertEqual(counts["ROOT"], [("ROOT", "MASS", "1"), ("ROOT", "COLLISION_SPHERE", "2"),
                                          ("ROOT", "AEROFOIL", "1")])
        self.assertEqual(counts["OTHER"], [("OTHER", tag, "0") for tag in BODY_LISTS])
        # INHERIT_TYPE copies the AEROFOIL list but never the MASS or COLLISION_SPHERE heads.
        self.assertEqual(counts["CHILD"], [("CHILD", "MASS", "1"), ("CHILD", "COLLISION_SPHERE", "0"),
                                           ("CHILD", "AEROFOIL", "1")])
        self.assertEqual(counts["GRANDCHILD"], [("GRANDCHILD", "MASS", "0"), ("GRANDCHILD", "COLLISION_SPHERE", "0"),
                                                ("GRANDCHILD", "AEROFOIL", "1")])

    def test_overwritten_declarations_and_warnings_are_listed_under_the_matrix(self):
        page = self.build()
        self.assertIn('<p id="body-overwritten">Declared before <code>INHERIT_TYPE</code> and overwritten by the copy, '
                      f'so shown in no cell: {body_line_link("CHILD", 27, "CHILD line 27")} (<code>:DIMENSIONS</code>), '
                      f'{body_line_link("CHILD", 28, "CHILD line 28")} (<code>:MODEL_CD_FACTOR</code>).</p>', page)
        self.assertIn('<p id="body-warnings">The copy calls its "Possibly overwriting" warning for '
                      f'<code>:MODEL_CD_FACTOR</code> declared on {body_line_link("CHILD", 28, "CHILD line 28")}, '
                      f'copied over on {body_line_link("CHILD", 29, "CHILD line 29")}.</p>', page)
        self.assertNotIn("CHILD line 27", body_matrix_of(page))
        quiet = self.build(bodies=self.bodies(COMPARE_BODIES.replace(":DIMENSIONS 1.0 2.0 3.0\n:MODEL_CD_FACTOR 0.5\n",
                                                                     "")))
        self.assertNotIn('id="body-overwritten"', quiet)
        self.assertNotIn('id="body-warnings"', quiet)

    def test_every_body_page_link_names_an_id_on_the_body_page(self):
        page = self.build()
        body_dossier.build(self.root / "bodies.json", self.pe, self.output.parent / body_dossier.PAGE,
                           revision="0123abcd", game_dir=self.game)
        ids = set(Links((self.output.parent / body_dossier.PAGE).read_text(encoding="utf-8")).ids)
        links = Links(page)
        fragments = [href.removeprefix("bodies.html#") for href in links.hrefs if href.startswith("bodies.html#")]
        self.assertEqual([fragment for fragment in fragments if fragment not in ids], [])
        # Per body: its name, 3 list counts and every cell with a value (the 4 zero-filled cells have none); per
        # inheriting body its "Effective fields" table; per column its store row; and the 2 overwritten lines and the
        # warning's 2 lines under the matrix.
        values = len(BODY_NAMES) * 10 - 4
        self.assertEqual(sum("-line-" in fragment for fragment in fragments), values + 2 + 2)
        self.assertEqual(sum(fragment.endswith("-effective") for fragment in fragments), 2)
        self.assertEqual(sum(fragment.startswith("body-store-") for fragment in fragments), 10)
        self.assertEqual(sum(fragment.startswith("body-list-") for fragment in fragments), 3)
        self.assertEqual(sum("-list-" in fragment and not fragment.startswith("body-list-") for fragment in fragments),
                         len(BODY_NAMES) * 3)
        self.assertEqual([href for href in links.hrefs if href.startswith("#") and href[1:] not in links.ids], [])
        self.assertEqual(len(links.ids), len(set(links.ids)))

    def test_section_follows_brakes_and_sits_in_a_scrolling_wrapper(self):
        page = self.build()
        self.assertLess(page.index('<h2 id="brakes">'), page.index('<h2 id="bodies">'))
        self.assertIn('<div class="wide"><table class="matrix bodies">', page)
        bodies = page[page.index('<h2 id="bodies">'):]
        for text in ("This page claims no units and no physics, aerodynamic or mass meaning",
                     "2 roots, which declare their own values, and 2 bodies that inherit",
                     "This <code>BODYDATA.DAT</code> is not the demo's, so these counts are not checked against "
                     "<code>BODY_FIELD_COUNTS</code>."):
            self.assertIn(text, bodies)

    def test_other_sections_are_unchanged_by_the_bodies(self):
        # Two different BODYDATA.DAT files change only the shared header and the body section.
        first = self.build()
        second = self.build(bodies=self.bodies(COMPARE_BODIES.replace("0.4200", "0.43").replace("OTHER", "SPARE")))
        start, end = first.index('<h2 id="gearboxes">'), first.index('<h2 id="bodies">')
        self.assertEqual(second[second.index('<h2 id="gearboxes">'):second.index('<h2 id="bodies">')],
                         first[start:end])
        self.assertNotEqual(second[end:], first[end:])


class BodyDifferencesTests(CompareTestCase):
    def differences(self, text=COMPARE_BODIES):
        bodies = self.bodies(text)
        return record_compare.body_differences(
            record_compare.check_bodies(bodies, (self.game / DATABASES["bodies"]).read_bytes())["bodies"])

    def test_numbers_group_by_number_names_by_name_and_recomputed_values_by_bits(self):
        found = self.differences()
        self.assertEqual(list(found), [offset for _, offset, _ in BODY_COLUMNS])
        shown = {offset: ([(group["forms"], group["bodies"]) for group in entry["groups"]],
                          [(group["value"], group["bits"], group["forms"], group["bodies"]) for group in entry["recomputed"]],
                          entry["zero_filled"]) for offset, entry in found.items()}
        # 0.42 as written, 0.420 and the inherited and declared 0.4200 are one number, each spelling kept.
        self.assertEqual(shown["0x3c"], ([(["0.42", "0.420", "0.4200"], BODY_NAMES)], [], []))
        self.assertEqual(shown["0x30"], ([(["0.42", "0.420"], BODY_NAMES)], [], []))
        self.assertEqual(shown["0x34"], ([(["0.42"], ["ROOT", "CHILD", "GRANDCHILD"]), (["0.5"], ["OTHER"])], [], []))
        self.assertEqual(shown["0x40"], ([(["2", "2.00"], ["OTHER", "CHILD", "GRANDCHILD"])], [], ["ROOT"]))
        self.assertEqual(shown["0x00"], ([(["1"], ["ROOT"])], [], ["OTHER", "CHILD", "GRANDCHILD"]))
        self.assertEqual(shown["0x54"], ([(["3.0"], ["OTHER"])],
                                         [(2.75, "0x40300000", ["0.0"], ["ROOT", "CHILD", "GRANDCHILD"])], []))
        self.assertEqual(shown["0x5c"], ([(["CHILDSHAPE"], ["CHILD"]), (["GRANDSHAPE"], ["GRANDCHILD"]),
                                          (["ROOTSHAPE"], ["ROOT", "OTHER"])], [], []))

    def test_table_rows_counts_and_same_in_all(self):
        table = body_differences_of(self.build())
        rows = dict(re.findall(r'<tr id="differs-body-(\w+-0x[0-9a-f]+)">(.*?)</tr>', table))
        self.assertEqual(list(rows), [f"{tag}-{offset}" for tag, offset, _ in BODY_COLUMNS])
        self.assertIn('<td>1, by number</td><td><span class="label">same in all 4</span>: <code>0.42</code>, '
                      "<code>0.420</code>, <code>0.4200</code></td><td>2 inheriting: 1 declared, 1 inherited, 0 "
                      "zero-filled</td>", rows["MODEL_CD_FACTOR-0x3c"])
        self.assertIn("<td>2 inheriting: 0 declared, 0 inherited, 2 zero-filled</td>", rows["GENERIC_BODY_FLAG-0x00"])
        self.assertIn(f'<li><span class="label">{ZERO_FILLED}</span>, no value (1): '
                      '<a href="#compare-body-ROOT">ROOT</a></li>', rows["MODEL_DOWNFORCE_FACTOR-0x40"])
        self.assertIn("<td>2, by number, 1 recomputed by float32 bits</td>", rows["DIMENSIONS-0x54"])
        self.assertIn(f'<li><span class="num">2.75</span> (<code>0x40300000</code>), {RECOMPUTED} from declared '
                      '<code>0.0</code> (3): <a href="#compare-body-ROOT">ROOT</a>, <a href="#compare-body-CHILD">'
                      'CHILD</a>, <a href="#compare-body-GRANDCHILD">GRANDCHILD</a></li>', rows["DIMENSIONS-0x54"])
        self.assertIn("<td>3, by name</td>", rows["OBJECT_3D_SHAPE-0x5c"])
        self.assertEqual(sum("same in all" in row for row in rows.values()), 2)

    def test_long_body_lists_are_collapsed(self):
        many = COMPARE_BODIES.replace(":END\n", "".join(f":TYPE EXTRA{i}\n:INHERIT_TYPE OTHER\n:OBJECT_3D_SHAPE X\n"
                                                        for i in range(10)) + ":END\n")
        table = body_differences_of(self.build(bodies=self.bodies(many)))
        rows = dict(re.findall(r'<tr id="differs-body-(\w+-0x[0-9a-f]+)">(.*?)</tr>', table))
        self.assertIn('<code>1</code> (11): <details><summary>11 bodies</summary><a href="#compare-body-OTHER">OTHER'
                      "</a>, ", rows["OPEN_TOP-0x1c"])
        self.assertNotIn("<details>", rows["OPEN_TOP-0x1c"].split("<li>")[1])

    def test_demo_counts_are_checked_only_for_the_demo_bodydata(self):
        bodies = self.bodies()
        counts = record_compare.body_field_counts(bodies["effective_fields"])
        self.assertEqual(counts["MODEL_CD_FACTOR"], {"inherited": 1, "declared": 1})
        page = self.build(bodies=bodies, body_counts=counts)
        self.assertIn("For the demo's <code>BODYDATA.DAT</code> these counts are the ones <code>scripts/text_database.py"
                      "</code> records in <code>BODY_FIELD_COUNTS</code>; the page is not written when they differ.",
                      page)
        manifest = json.loads((REPO_ROOT / "analysis/demo-file-manifest.json").read_text())
        demo = next(item["sha256"] for item in manifest if item["path"] == DATABASES["bodies"])
        self.assertIs(record_compare.demo_body_counts({"source": DATABASES["bodies"], "sha256": demo}),
                      BODY_FIELD_COUNTS)
        self.assertIsNone(record_compare.demo_body_counts({"source": DATABASES["bodies"], "sha256": "0" * 64}))
        self.assertIsNone(record_compare.demo_body_counts({"source": DATABASES["brakes"], "sha256": demo}))

    def test_counts_that_differ_from_the_record_are_refused_only_for_the_demo(self):
        bodies = self.bodies()
        # A manifest that names this BODYDATA.DAT as the demo's: its counts are not BODY_FIELD_COUNTS.
        manifest = self.root / "manifest.json"
        manifest.write_text(json.dumps([{"path": DATABASES["bodies"], "sha256": bodies["sha256"]}]), encoding="utf-8")
        with self.assertRaises(ValueError) as caught:
            self.build(bodies=bodies, manifest=manifest)
        self.assertIn("The inheriting bodies' effective field counts differ from BODY_FIELD_COUNTS: GENERIC_BODY_FLAG "
                      f"{{'{ZERO_FILLED}': 2}}, not {{'{ZERO_FILLED}': 50}}", str(caught.exception))
        self.assertFalse(self.output.exists())
        # The same file under another manifest is not the demo's, so nothing records its counts.
        manifest.write_text(json.dumps([{"path": DATABASES["bodies"], "sha256": "0" * 64}]), encoding="utf-8")
        self.assertIn("not checked against <code>BODY_FIELD_COUNTS</code>", self.build(bodies=bodies, manifest=manifest))
        counts = record_compare.body_field_counts(bodies["effective_fields"])
        with self.assertRaises(ValueError) as caught:
            self.build(bodies=bodies, body_counts={**counts, "OPEN_TOP": {"inherited": 1, "declared": 1}})
        self.assertIn("OPEN_TOP {'inherited': 2}, not {'inherited': 1, 'declared': 1}", str(caught.exception))


class BodyRefusalTests(CompareTestCase):
    def reject_bodies(self, fragment, bodies):
        self.reject(fragment, database=self.database(), bodies=bodies)

    def tampered(self, name, change, key="records"):
        """bodies.json with `change` applied to body `name`'s record (or its `effective_fields` entry)."""
        bodies = self.bodies()
        if key == "records":
            change(next(record for record in bodies["records"] if record["type"] == name))
        else:
            change(bodies[key][name])
        return bodies

    def test_bodydata_that_does_not_match_bodies_json(self):
        bodies = self.bodies()
        write_bodies(self.game, COMPARE_BODIES.replace("0.4200", "0.43"))
        self.reject_bodies("DATA/ASCII/CARS/BODYDATA.DAT does not match bodies.json's SHA-256", bodies)

    def test_missing_bodydata(self):
        bodies = self.bodies()
        (self.game / DATABASES["bodies"]).unlink()
        with self.assertRaisesRegex(ValueError, "BODYDATA.DAT not found under"):
            self.build(bodies=bodies)
        self.assertFalse(self.output.exists())

    def test_effective_fields_or_lists_that_differ_from_text_database(self):
        def fields(entry):
            entry["fields"]["OPEN_TOP"]["source_line"] = 19
        self.reject_bodies("bodies.json effective_fields disagrees with the record declarations",
                           self.tampered("CHILD", fields, "effective_fields"))

        def lists(entry):
            entry["MASS"]["loader_order"] = []
        self.reject_bodies("bodies.json lists disagree with the record declarations",
                           self.tampered("CHILD", lists, "lists"))

    def test_inheriting_body_without_effective_fields(self):
        bodies = self.bodies()
        del bodies["effective_fields"]["CHILD"]
        self.reject_bodies("body 'CHILD' (line 25) declares :INHERIT_TYPE, but bodies.json gives it no "
                           "effective_fields", bodies)

    def test_unresolved_items(self):
        def change(entry):
            entry["unresolved"] = ["MASS"]
        self.reject_bodies("body 'CHILD' (line 25): bodies.json lists unresolved tags MASS",
                           self.tampered("CHILD", change, "effective_fields"))

    def test_unmapped_tags_and_untagged_lines(self):
        def field(record):
            record["fields"]["CAPACITY"] = {"line": 5, "values": [1.5]}
        self.reject_bodies("body 'ROOT' (line 2) declares tags with no byte-checked store: CAPACITY",
                           self.tampered("ROOT", field))

        def repeated(record):
            record["repeated"]["BALLAST"] = []
        self.reject_bodies("body 'ROOT' (line 2) declares tags with no byte-checked store: BALLAST",
                           self.tampered("ROOT", repeated))

        def untagged(record):
            record["untagged"] = [{"line": 20, "tokens": ["OPEN_TOP", "1"]}]
        self.reject_bodies("body 'OTHER' (line 18) has untagged lines (20)", self.tampered("OTHER", untagged))

    def test_rows_or_the_wrong_value_count(self):
        def rows(record):
            record["fields"]["OPEN_TOP"]["rows"] = [[1]]
        self.reject_bodies("body 'OTHER' (line 18): :OPEN_TOP on line 19 is not 1 inline value, one per value the "
                           "loader reads", self.tampered("OTHER", rows))

        def two(record):
            record["fields"]["DIMENSIONS"]["values"] = [1.0, 2.0]
        self.reject_bodies("body 'OTHER' (line 18): :DIMENSIONS on line 23 is not 3 inline values",
                           self.tampered("OTHER", two))

    def test_number_tag_that_is_not_a_number(self):
        def change(record):
            record["fields"]["BUMPER_HEIGHT"]["values"] = [0.42, "HIGH"]
        self.reject_bodies("body 'OTHER' (line 18): :BUMPER_HEIGHT on line 20 is read as a number, but 'HIGH' is not "
                           "a number", self.tampered("OTHER", change))

    def test_written_token_that_disagrees_with_the_json(self):
        def second(record):
            record["fields"]["BUMPER_HEIGHT"]["values"] = [0.42, 0.6]
        self.reject_bodies("body 'OTHER' (line 18): line 20 of DATA/ASCII/CARS/BODYDATA.DAT declares '0.5', but "
                           "bodies.json holds 0.6", self.tampered("OTHER", second))

        def kind(record):
            record["fields"]["MODEL_DOWNFORCE_FACTOR"]["values"] = [2.0]
        self.reject_bodies("declares '2', but bodies.json holds 2.0", self.tampered("OTHER", kind))

        def name(record):
            record["fields"]["OBJECT_3D_SHAPE"]["values"] = ["OTHERSHAPE"]
        self.reject_bodies("declares 'ROOTSHAPE', but bodies.json holds 'OTHERSHAPE'", self.tampered("OTHER", name))

        def line(record):
            record["fields"]["OPEN_TOP"]["line"] = 20
        self.reject_bodies("body 'OTHER' (line 18): line 20 of DATA/ASCII/CARS/BODYDATA.DAT is not ':OPEN_TOP' and 1 "
                           "value", self.tampered("OTHER", line))


def setup_matrix_of(page):
    start = page.index('<table class="matrix setups">')
    return page[start:page.index("</table>", start)]


def setup_cells(page, name):
    """Setup `name`'s matrix cells after its name, as their contents."""
    row = setup_matrix_of(page)
    row = row[row.index(f'<tr id="compare-setup-{name}">'):]
    return re.findall(r"<td(?: class=\"num\")?>(.*?)</td>", row[:row.index("</tr>")])[1:]


def setup_differences_of(page):
    start = page.index('<h3 id="setup-differences">')
    return page[start:page.index("</table>", start)]


def setup_value(name, line, text, note):
    return (f'<span class="num"><a href="setups.html#setup-{name}-line-{line}" title="{name} line {line}">{text}</a>'
            f"</span><br><small>{note}</small>")


SETUP_ZERO = f'<span class="label">{ZERO_FILLED}</span><br><small>not declared, no value'
# The 30 stored offsets, in order, with the tag and the value's position each holds.
SETUP_COLUMNS = [
    ("RELAXATION_LENGTH", "0x18", "one value"), ("BRAKE_PAD_FRICTION", "0x48", "1st of 2"),
    ("BRAKE_PAD_FRICTION", "0x4c", "2nd of 2"), ("BRAKE_DISTRIBUTION", "0x50", "one value"),
    *((tag, offset, position) for tag, pair in (
        ("CAR_GROUND_CLEARANCE", ("0x64", "0x68")), ("ANTI_ROLLBAR_STIFFNESS", ("0x70", "0x74")),
        ("ANTI_DIVE_STIFFNESS", ("0x7c", "0x80")), ("SUSPENSION_MOE", ("0x88", "0x8c")),
        ("SUSPENSION_DAMPING", ("0x94", "0x98")), ("SUSPENSION_MIN_EXTENSION", ("0xb8", "0xbc")),
        ("SUSPENSION_MAX_EXTENSION", ("0xc4", "0xc8")), ("SUSPENSION_UPPER_TIE_LENGTH", ("0xd0", "0xd4")),
        ("SUSPENSION_LOWER_TIE_LENGTH", ("0xdc", "0xe0")), ("SUSPENSION_INNER_TIE_SPACING", ("0xe8", "0xec")),
        ("SUSPENSION_OUTER_TIE_SPACING", ("0xf4", "0xf8")), ("WHEEL_SPACING", ("0x100", "0x104")),
        ("WHEEL_TOE_IN", ("0x10c", "0x110")))
      for offset, position in zip(pair, ("1st of 2", "2nd of 2"), strict=True))]
# The mapped-handler tags, in the order of the lowest record offset each writes, as the setup page lists them.
HANDLER_TAGS = ["GEARING_ARRAY", "AEROFOIL_ANGLES", "SUSPENSION_NATURAL_LENGTH", "MASS"]


class SetupMatrixTests(CompareTestCase):
    def test_one_row_per_setup_and_one_column_per_stored_offset(self):
        page = self.build()
        matrix = setup_matrix_of(page)
        rows = re.findall(r'<tr id="compare-setup-(\w+)"><td><a href="setups\.html#setup-(\w+)">(\w+)</a>', matrix)
        self.assertEqual(rows, [(name, name, name) for name in SETUP_NAMES])
        header = matrix.split("</tr>")[0]
        columns = re.findall(r'<th><a href="setups\.html#setup-store-(\w+)"><code>(\w+)</code></a><br><small>([^<]+)'
                             r"<br><code>\+ (0x[0-9a-f]+)</code>, dword<br>float</small></th>", header)
        self.assertEqual([(tag, offset, position) for tag, _, position, offset in columns], SETUP_COLUMNS)
        self.assertTrue(all(link == tag for link, tag, _, _ in columns))
        self.assertEqual(len(columns), len(record_compare.setup_columns()))
        self.assertEqual([tag for tag, _, _ in SETUP_COLUMNS], [tag for tag, _, _, _ in record_compare.setup_columns()])
        for tag in HANDLER_TAGS:
            with self.subTest(tag=tag):
                self.assertNotIn(f"<code>{tag}</code></a><br><small>", header)
        self.assertIn('<a href="setups.html#setup-store-RELAXATION_LENGTH"><code>RELAXATION_LENGTH</code></a><br>'
                      "<small>one value<br><code>+ 0x18</code>, dword<br>float</small>", header)
        self.assertIn("<small>root</small>", matrix)
        self.assertIn('<tr id="compare-setup-CHILD"><td><a href="setups.html#setup-CHILD">CHILD</a><br><small>inherits '
                      '<a href="#compare-setup-ROAD">ROAD</a></small></td>', matrix)

    def test_cells_show_the_effective_value_as_written_with_its_source(self):
        page = self.build()
        road = setup_cells(page, "ROAD")
        self.assertEqual(len(road), 30)
        self.assertEqual(road[0], setup_value("ROAD", 3, "0.75", "declared"))
        # The comma between BRAKE_PAD_FRICTION's two values is dropped, and 0.5 and 0.50 stay as written.
        self.assertEqual(road[1:4], [setup_value("ROAD", 8, "0.5", "declared"),
                                     setup_value("ROAD", 8, "0.50", "declared"),
                                     setup_value("ROAD", 9, "0.80", "declared")])
        self.assertEqual(road[4], SETUP_ZERO + "</small>")
        self.assertEqual(road[10:12], [setup_value("ROAD", 4, "30000.00", "declared"),
                                       setup_value("ROAD", 4, "31000.00", "declared")])
        track = setup_cells(page, "TRACK")
        self.assertEqual(track[0], setup_value("TRACK", 17, "1", "declared"))
        self.assertEqual(track[3], setup_value("TRACK", 16, "0.8", "declared"))
        self.assertEqual(track[14:16], [setup_value("TRACK", 15, "-0.675", "declared"),
                                        setup_value("TRACK", 15, "-0.68", "declared")])
        inherited_road = 'inherited from <a href="#compare-setup-ROAD">ROAD</a>'
        child = setup_cells(page, "CHILD")
        self.assertEqual(child[0], setup_value("CHILD", 22, "1.0", "declared"))
        # CHILD's own BRAKE_DISTRIBUTION 0.9 comes before its INHERIT_TYPE, so the copy overwrites it.
        self.assertEqual(child[3], setup_value("ROAD", 9, "0.80", inherited_road))
        self.assertEqual(child[4], SETUP_ZERO + ", path CHILD &rarr; ROAD</small>")
        grandchild = setup_cells(page, "GRANDCHILD")
        self.assertEqual(grandchild[0], setup_value("CHILD", 22, "1.0",
                                                    'inherited from <a href="#compare-setup-CHILD">CHILD</a>'))
        self.assertEqual(grandchild[3], setup_value("ROAD", 9, "0.80",
                                                    inherited_road + ", path GRANDCHILD &rarr; CHILD &rarr; ROAD"))
        self.assertEqual(grandchild[28:30], [setup_value("GRANDCHILD", 26, "0.1", "declared"),
                                             setup_value("GRANDCHILD", 26, "0.0", "declared")])
        self.assertIn('<p id="setup-overwritten">Declared before <code>INHERIT_TYPE</code> and overwritten by the copy, '
                      'so shown in no cell: <a href="setups.html#setup-CHILD-line-20" title="CHILD line 20">CHILD line '
                      "20</a> (<code>:BRAKE_DISTRIBUTION</code>).</p>", page)

    def test_mapped_handler_tags_are_named_and_linked_but_get_no_column(self):
        page = self.build()
        start = page.index('<p id="setup-handlers">')
        sentence = page[start:page.index("</p>", start)]
        self.assertEqual(re.findall(r'<a href="setups\.html#setup-store-(\w+)">', sentence), HANDLER_TAGS)
        self.assertIn("not shown on this page yet", sentence)

    def test_scope_claims_no_meaning_and_links_the_byte_checked_copy(self):
        page = self.build()
        start = page.index('<h2 id="setups">')
        section = page[start:page.index('<h3 id="setup-matrix">', start)]
        self.assertIn('<a href="routines.html#asm-copy_setup_record"><code>copy_setup_record</code></a> '
                      "(<code>0x00524700</code>)", section)
        self.assertIn("are byte-checked", section)
        self.assertIn("This page claims no units and no physics, gear, angle or front/rear meaning", section)
        self.assertNotRegex(page[start:], r"\b(?:metres|meters|kg|newtons?|degrees|radians|seconds)\b")

    def test_every_setup_page_link_names_an_id_on_the_setup_page(self):
        usage = {"engines": {}, "gearboxes": {}, "tyres": {}, "brakes": {}, "bodies": {},
                 "setups": {"CHILD": [("A", "CAR_SETUP_TYPE", "byte-checked")]}}
        setups = self.setups()
        setups_path = self.root / "setups-page.json"
        setups_path.write_text(json.dumps(setups), encoding="utf-8")
        setup_page = self.output.parent / setup_dossier.PAGE
        setup_dossier.build(setups_path, self.pe, setup_page, revision="0123abcd", car_usage=usage, game_dir=self.game)
        ids = set(Links(setup_page.read_text(encoding="utf-8")).ids)
        page = self.build(setups=setups)
        hrefs = [href.split("#", 1)[1] for href in Links(page).hrefs if href.startswith("setups.html#")]
        self.assertGreater(len(hrefs), 60)
        self.assertEqual(sorted(set(hrefs) - ids), [])
        self.assertIn("setup-ROAD", hrefs)
        self.assertIn("setup-store-WHEEL_TOE_IN", hrefs)
        self.assertIn("setup-store-GEARING_ARRAY", hrefs)
        self.assertIn("setup-GRANDCHILD-line-26", hrefs)
        page_ids = Links(page).ids
        self.assertEqual(len(page_ids), len(set(page_ids)))
        self.assertEqual({href[1:] for href in Links(page).hrefs if href.startswith("#")} - set(page_ids), set())


class SetupDifferencesTests(CompareTestCase):
    def test_values_group_by_number_with_zero_filled_cells_apart(self):
        found = record_compare.setup_differences(record_compare.check_setups(
            self.setups(), (self.game / DATABASES["setups"]).read_bytes(), KNOWN_TAGS)["setups"])
        self.assertEqual(list(found), [offset for _, offset, _ in SETUP_COLUMNS])
        self.assertEqual(found["0x18"], {"groups": [{"forms": ["0.75"], "setups": ["ROAD"]},
                                                    {"forms": ["1", "1.0"], "setups": ["TRACK", "CHILD", "GRANDCHILD"]}],
                                         "zero_filled": []})
        self.assertEqual(found["0x50"], {"groups": [{"forms": ["0.80", "0.8"], "setups": SETUP_NAMES}],
                                         "zero_filled": []})
        self.assertEqual(found["0x48"], {"groups": [{"forms": ["0.5"], "setups": ["ROAD", "CHILD", "GRANDCHILD"]}],
                                         "zero_filled": ["TRACK"]})
        self.assertEqual(found["0x64"], {"groups": [], "zero_filled": SETUP_NAMES})
        self.assertEqual(found["0x10c"], {"groups": [{"forms": ["0.00"], "setups": ["ROAD", "CHILD"]},
                                                     {"forms": ["0.1"], "setups": ["GRANDCHILD"]}],
                                          "zero_filled": ["TRACK"]})

    def test_table_labels_single_values_and_counts_how_setups_get_each(self):
        table = setup_differences_of(self.build())
        rows = re.findall(r'<tr id="differs-setup-(\w+)-(0x[0-9a-f]+)">(.*?)</tr>', table)
        self.assertEqual([(tag, offset) for tag, offset, _ in rows], [(tag, offset) for tag, offset, _ in SETUP_COLUMNS])
        by_offset = {offset: row for _, offset, row in rows}
        self.assertIn('<td>1, by number</td><td><span class="label">same in all 4</span>: <code>0.80</code>, '
                      "<code>0.8</code></td><td>all 4: 2 declared, 2 inherited, 0 zero-filled (not declared)</td>",
                      by_offset["0x50"])
        self.assertIn("<td>2, by number</td><td><ul><li><code>0.75</code> (1): "
                      '<a href="#compare-setup-ROAD">ROAD</a></li><li><code>1</code>, <code>1.0</code> (3): '
                      '<a href="#compare-setup-TRACK">TRACK</a>, <a href="#compare-setup-CHILD">CHILD</a>, '
                      '<a href="#compare-setup-GRANDCHILD">GRANDCHILD</a></li></ul></td>'
                      "<td>all 4: 3 declared, 1 inherited, 0 zero-filled (not declared)</td>", by_offset["0x18"])
        self.assertIn(f'<li><span class="label">{ZERO_FILLED}</span>, not declared, no value (1): '
                      '<a href="#compare-setup-TRACK">TRACK</a></li>', by_offset["0x48"])
        self.assertIn("<td>0, by number</td>", by_offset["0x64"])
        self.assertIn("all 4: 0 declared, 0 inherited, 4 zero-filled (not declared)", by_offset["0x64"])
        self.assertIn("<code>BRAKE_<wbr>PAD_<wbr>FRICTION</code><br><small>1st of 2, <code>+ 0x48</code></small>",
                      by_offset["0x48"])
        # RELAXATION_LENGTH and WHEEL_TOE_IN's first value hold two values; BRAKE_PAD_FRICTION's, SUSPENSION_MOE's,
        # SUSPENSION_MIN_EXTENSION's and WHEEL_TOE_IN's two values are missing from some setups; no setup declares or
        # inherits the 20 values of the other ten two-value tags.
        self.assertIn("Of the 30 stored values, 2 hold more than one distinct value across the setups that have one, 8 "
                      "are zero-filled in some setups but not all, and 20 are zero-filled in every setup.", self.build())

    def test_long_lists_are_collapsed(self):
        text = COMPARE_SETUPS.replace(":END\n", "".join(f":CAR_TYPE MORE{i}\n:INHERIT_TYPE ROAD\n" for i in range(9))
                                      + ":END\n")
        table = setup_differences_of(self.build(setups=self.setups(text)))
        self.assertIn("<details><summary>11 setups</summary>", table)


class SetupDerivationTests(CompareTestCase):
    def test_stored_fields_are_effective_setup_fields_without_the_handler_replay(self):
        records = self.setups()["records"]
        expected = effective_setup_fields(records)
        found = record_compare.effective_setup_stores(records)
        self.assertEqual(set(found), {"CHILD", "GRANDCHILD"})
        for name, entry in found.items():
            self.assertEqual(entry["fields"], expected[name]["fields"])
            self.assertEqual(entry["unresolved"], expected[name]["unresolved"])
            self.assertEqual([item for item in expected[name]["overwritten"] if item["tag"] in SETUP_FIELD_STORES],
                             entry["overwritten"])

    def test_a_handler_value_the_replay_cannot_run_does_not_stop_the_page(self):
        text = COMPARE_SETUPS.replace("\t0, 2.70\n", "\t0, +0.90\n")
        page = self.build(setups=self.setups(text))
        self.assertEqual(setup_cells(page, "CHILD")[0], setup_value("CHILD", 22, "1.0", "declared"))

    def test_integers_are_grouped_without_rounding(self):
        text = (COMPARE_SETUPS.replace(":RELAXATION_LENGTH 0.75\n", ":RELAXATION_LENGTH 9007199254740992\n")
                .replace(":RELAXATION_LENGTH 1\n", ":RELAXATION_LENGTH 9007199254740993\n"))
        found = record_compare.setup_differences(record_compare.check_setups(
            self.setups(text), (self.game / DATABASES["setups"]).read_bytes(), KNOWN_TAGS)["setups"])
        self.assertEqual([group["forms"] for group in found["0x18"]["groups"]],
                         [["1.0"], ["9007199254740992"], ["9007199254740993"]])


class SetupRefusalTests(CompareTestCase):
    def reject_setups(self, fragment, setups):
        self.reject(fragment, database=self.database(), setups=setups)

    def test_carsetup_that_does_not_match_setups_json(self):
        setups = self.setups()
        write_setups(self.game, COMPARE_SETUPS.replace("0.75", "0.76"))
        self.reject_setups("DATA/ASCII/CARS/CARSETUP.DAT does not match setups.json's SHA-256", setups)

    def test_setups_json_line_that_is_not_the_files(self):
        setups = self.setups()
        setups["records"][0]["fields"]["RELAXATION_LENGTH"]["written"] = ["0.750"]
        setups["records"][0]["fields"]["RELAXATION_LENGTH"]["values"] = [0.75]
        self.reject_setups("setup 'ROAD': line 3 of DATA/ASCII/CARS/CARSETUP.DAT is not ':RELAXATION_LENGTH 0.750'",
                           setups)

    def test_missing_carsetup(self):
        setups = self.setups()
        (self.game / DATABASES["setups"]).unlink()
        with self.assertRaisesRegex(ValueError, "CARSETUP.DAT not found under"):
            self.build(setups=setups)
        self.assertFalse(self.output.exists())

    def test_written_token_that_does_not_parse_to_its_value(self):
        setups = self.setups()
        setups["records"][1]["fields"]["BRAKE_DISTRIBUTION"]["values"] = [0.9]
        self.reject_setups("written '0.8' does not parse to the values setups.json holds [0.9]", setups)

    def test_inherit_type_that_names_no_earlier_setup(self):
        setups = self.setups()
        setups["records"][2]["fields"]["INHERIT_TYPE"]["values"] = ["GRANDCHILD"]
        self.reject_setups("'CHILD' inherits 'GRANDCHILD', which is not an earlier record", setups)

    def test_setups_json_missing_a_declaration_the_file_holds(self):
        # Without CHILD's :INHERIT_TYPE every remaining line still matches the file, but its records do not.
        setups = self.setups()
        del setups["records"][2]["fields"]["INHERIT_TYPE"]
        self.reject_setups("setups.json's records are not what scripts/text_database.py parses from "
                           "DATA/ASCII/CARS/CARSETUP.DAT", setups)
        setups = self.setups()
        del setups["records"][3]
        self.reject_setups("setups.json's records are not what scripts/text_database.py parses from", setups)

    def test_unresolved_declaration(self):
        # No tag is dispatch-only now, so an unresolved declaration is simulated in the derivation.
        real = record_compare.effective_scalars

        def with_dispatch_only(records, stores=None):
            entries = real(records, stores)
            if stores is SETUP_FIELD_STORES:
                entries["CHILD"]["unmapped"].append({"tag": "SOMETHING", "line": 22, "status": "unmapped"})
            return entries
        with mock.patch.object(record_compare, "effective_scalars", with_dispatch_only):
            self.reject_setups("setup 'CHILD' (line 19) has unresolved declarations, as effective_setup_fields() lists "
                               "them: :SOMETHING (line 22)", self.setups())

    def test_ids_that_coincide(self):
        with mock.patch.object(record_compare, "setup_row_anchor", lambda name: "compare-setup"):
            self.reject_setups("These page anchors are not unique: compare-setup", self.setups())


class DemoManifestTests(unittest.TestCase):
    """analysis/demo-file-manifest.json is the 2004 demo's, restored byte for byte; Shuffle's lives beside it."""

    # The demo's text databases by the manifest restored from 00d16a1; the compare and car pages key on these.
    DEMO_SHA256 = {
        "DATA/ASCII/CARS/CARDATA.DAT": "57abd89d5b6ab2b2db72aef1995715fda9f3d6606701abb79b32e32a3c97f233",
        "DATA/ASCII/CARS/ENGDATA.DAT": "ec3d07b55f5e69b824acf91c15ea639afa18debdee0482faa131d2049b0380f8",
        "DATA/ASCII/CARS/TYREDATA.DAT": "2eb7b24b4a6869d0551c66caebd77799423082e815f07756a3cc8c30cc41af95",
    }

    def test_the_compare_and_car_pages_read_the_demo_manifest(self):
        self.assertEqual(record_compare.GAME_MANIFEST, REPO_ROOT / "analysis/demo-file-manifest.json")

    def test_the_demo_manifest_holds_the_demos_773_files_and_text_databases(self):
        manifest = json.loads(record_compare.GAME_MANIFEST.read_text())
        self.assertEqual(len(manifest), 773)
        self.assertEqual(sum(item["size"] for item in manifest), 36_701_680)
        recorded = {item["path"]: item["sha256"] for item in manifest}
        for path, sha256 in self.DEMO_SHA256.items():
            with self.subTest(path=path):
                self.assertEqual(recorded[path], sha256)
        for name in ("engines", "tyres", "cars"):
            with self.subTest(database=name):
                self.assertTrue(record_compare.is_demo({"source": DATABASES[name],
                                                        "sha256": self.DEMO_SHA256[DATABASES[name]]}))

    def test_shuffles_text_databases_are_not_the_demos(self):
        shuffle = json.loads((REPO_ROOT / "analysis/game-file-manifest.json").read_text())
        recorded = {item["path"]: item["sha256"] for item in shuffle}
        for path in self.DEMO_SHA256:
            with self.subTest(path=path):
                self.assertFalse(record_compare.is_demo({"source": path, "sha256": recorded.get(path, "")}))


class ScriptTests(unittest.TestCase):
    def run_script(self, *args):
        return subprocess.run([sys.executable, str(SCRIPT), *args], capture_output=True, text=True, check=False,
                              timeout=60)

    def test_refusal_exits_non_zero_without_a_traceback(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            game = root / "game"
            write_gearboxes(game, COMPARE_GEARBOXES.replace(":DIFF_TYPE QUAIFE\n", ""))
            gearboxes = root / "gearboxes.json"
            gearboxes.write_text(json.dumps(read_database(game, DATABASES["gearboxes"], KNOWN_TAGS)), encoding="utf-8")
            engines = root / "engines.json"
            engines.write_text(json.dumps(write_engines(game)), encoding="utf-8")
            tyres = root / "tyres.json"
            tyres.write_text(json.dumps(write_tyres(game)), encoding="utf-8")
            brakes = root / "brakes.json"
            brakes.write_text(json.dumps(write_brakes(game)), encoding="utf-8")
            bodies = root / "bodies.json"
            bodies.write_text(json.dumps(write_bodies(game)), encoding="utf-8")
            setups = root / "setups.json"
            setups.write_text(json.dumps(write_setups(game)), encoding="utf-8")
            output = root / "compare.html"
            inputs = ("--gearboxes", str(gearboxes), "--engines", str(engines), "--tyres", str(tyres), "--brakes",
                      str(brakes), "--bodies", str(bodies), "--setups", str(setups), "--game", str(game))
            result = self.run_script(*inputs, "--output", str(output))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("record_compare.py: gearbox 'TRACK' (line 13) does not declare DIFF_TYPE", result.stderr)
            self.assertNotIn("Traceback", result.stderr)
            self.assertFalse(output.exists())
            write_gearboxes(game, COMPARE_GEARBOXES)
            gearboxes.write_text(json.dumps(read_database(game, DATABASES["gearboxes"], KNOWN_TAGS)), encoding="utf-8")
            result = self.run_script(*inputs, "--output", str(output))
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("Compared 3 gearboxes, 6 engines, 3 tyres, 3 brakes, 4 bodies and 4 setups field by field",
                          result.stdout)
            self.assertTrue(output.is_file())
            output.unlink()
            # An engine refusal exits the same way.
            engines.write_text(json.dumps(write_engines(game, COMPARE_ENGINES.replace(":CAPACITY 6\n", ":CAPACITY 6 7\n"))),
                               encoding="utf-8")
            result = self.run_script(*inputs, "--output", str(output))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("record_compare.py: engine 'CHILD' (line 13): :CAPACITY on line 15 is not a single inline value",
                          result.stderr)
            self.assertNotIn("Traceback", result.stderr)
            self.assertFalse(output.exists())
            # And a tyre refusal.
            engines.write_text(json.dumps(write_engines(game)), encoding="utf-8")
            tyres.write_text(json.dumps(write_tyres(game, COMPARE_TYRES.replace(":RADIUS 0.50\n", ":RADIUS 0.5 0.6\n"))),
                             encoding="utf-8")
            result = self.run_script(*inputs, "--output", str(output))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("record_compare.py: tyre 'CHILD' (line 29): :RADIUS on line 31 is not a single inline value",
                          result.stderr)
            self.assertNotIn("Traceback", result.stderr)
            self.assertFalse(output.exists())
            # And a brake refusal.
            tyres.write_text(json.dumps(write_tyres(game)), encoding="utf-8")
            brakes.write_text(json.dumps(write_brakes(game, INHERITING_BRAKES)), encoding="utf-8")
            result = self.run_script(*inputs, "--output", str(output))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("record_compare.py: brake 'TRACK' (line 8) declares :INHERIT_TYPE on line 9", result.stderr)
            self.assertNotIn("Traceback", result.stderr)
            self.assertFalse(output.exists())
            # And a body refusal.
            brakes.write_text(json.dumps(write_brakes(game)), encoding="utf-8")
            write_bodies(game, COMPARE_BODIES.replace("0.4200", "0.43"))
            result = self.run_script(*inputs, "--output", str(output))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("record_compare.py: DATA/ASCII/CARS/BODYDATA.DAT does not match bodies.json's SHA-256",
                          result.stderr)
            self.assertNotIn("Traceback", result.stderr)
            self.assertFalse(output.exists())
            # And a setup refusal.
            write_bodies(game)
            write_setups(game, COMPARE_SETUPS.replace(":RELAXATION_LENGTH 0.75\n", ":RELAXATION_LENGTH 0.76\n"))
            result = self.run_script(*inputs, "--output", str(output))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("record_compare.py: DATA/ASCII/CARS/CARSETUP.DAT does not match setups.json's SHA-256",
                          result.stderr)
            self.assertNotIn("Traceback", result.stderr)
            self.assertFalse(output.exists())

    def test_help_documents_flags_and_defaults(self):
        result = self.run_script("--help")
        self.assertEqual(result.returncode, 0)
        text = " ".join(result.stdout.split())
        self.assertRegex(text, r"--game .*default: [^)]*inputs/extracted/Program_Executable_Files\)")
        self.assertRegex(text, r"--engines .*default: [^)]*engines\.json\)")
        self.assertRegex(text, r"--tyres .*default: [^)]*tyres\.json\)")
        self.assertRegex(text, r"--brakes .*default: [^)]*brakes\.json\)")
        self.assertRegex(text, r"--bodies .*default: [^)]*bodies\.json\)")
        self.assertRegex(text, r"--setups .*default: [^)]*setups\.json\)")
        self.assertRegex(text, r"--selected .*default: [^)]*analysis/selected\)")
        self.assertRegex(text, r"--tags .*default: [^)]*analysis/tags\.json\)")
        self.assertRegex(text, r"--status .*default: [^)]*analysis/annotated/status\.json\)")
        self.assertRegex(text, r"--output .*default: [^)]*artifacts/dossier/compare\.html\)")


if __name__ == "__main__":
    unittest.main()
