"""Synthetic research-directory tests: fixture game files and analysis inputs, no demo needed."""
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
import build_research
import record_dossier
from dossier_common import INDEX_PAGE, NOTICE_LINKS, rights_notice
from fr3_common import DEMO_PAGE
from text_database import (BYTE_CHECKED, DATABASES, DECLARED, REPO_ROOT, SCALAR_COPY_CALL, SCALAR_COPY_SPAN,
                           TYRE_SCALAR_STORES)
from verify_web import ISSUES_PAGE, RIGHTS_CREDIT

from test_open_questions import QUESTION_ENGINES, question_manifest, question_pcg_index, question_verification
from test_record_compare import COMPARE_GEARBOXES
from test_tyre_dossier import ACCESSOR_SITES, LOADER_SITES, TYRES

SCRIPT = REPO_ROOT / "scripts/build_research.py"
PE = json.loads((REPO_ROOT / "analysis/pe-metadata.json").read_text())
PAGES = ("index.html", "cars.html", "engines.html", "gearboxes.html", "compare.html", "tyres.html", "brakes.html", "bodies.html",
         "setups.html", "pcg.html", "routines.html", "questions.html")
ASM = tuple(sorted(f"evidence/selected/{path.name}" for path in (REPO_ROOT / "analysis/selected").glob("*.asm")))
EVIDENCE = ("evidence/annotated/selected.c", "evidence/annotated/status.json", "evidence/pcg-index.json", *ASM,
            "evidence/selected/field-evidence.json", "evidence/tags.json", "evidence/unpacked-manifest.json")
# The car loader's store of the back tyre record; without it in field-evidence.json, CAR_BACK_TYRE_TYPE is declared by
# name.
BACK_TYRE_STORE = 0x005210AC
COUNTS = {"cars": 3, "engines": 7, "gearboxes": 3, "compared_gearboxes": 3, "compared_engines": 7, "compared_tyres": 3, "tyres": 3, "brakes": 2, "compared_brakes": 2, "bodies": 2, "compared_bodies": 2, "setups": 2, "compared_setups": 2, "pcg_collections": 2, "pcg_graphics": 5, "routines": 25,
          "questions": 3}


# Three cars whose references resolve against the engines, gearboxes, tyres and brakes below; cars.html shows them,
# and the analysis bundle packages cars.json. COUPE names a record of each kind another car names too, so the entrance
# page's #car-shared-records answer has records to show: it traces the engine BASE, which ROADSTER also names.
CARS = """:CAR_TYPE ROADSTER
:CAR_ENGINE_TYPE BASE
:CAR_GEARBOX_TYPE ROAD
:CAR_FRONT_TYRE_TYPE ROOT
:CAR_BACK_TYRE_TYPE MID
:CAR_BRAKE_TYPE ROAD
:CAR_PERFORMANCE AGILITY 0.5
:CAR_PERFORMANCE SPEED 0.2
:CAR_BODY_TYPE ROADSTER_BODY
:CAR_SETUP_TYPE ROADSTER_SETUP
:CAR_TYPE RALLY_CAR
:CAR_ENGINE_TYPE CHILD
:CAR_GEARBOX_TYPE RALLY
:CAR_FRONT_TYRE_TYPE CHILD
:CAR_BACK_TYRE_TYPE CHILD
:CAR_BRAKE_TYPE TRACK
:CAR_BODY_TYPE COUPE_BODY
:CAR_SETUP_TYPE COUPE_SETUP
:VALID_LIVERY DEFAULT RALLYD
:CAR_TYPE COUPE
:CAR_ENGINE_TYPE BASE
:CAR_GEARBOX_TYPE RALLY
:CAR_FRONT_TYRE_TYPE CHILD
:CAR_BACK_TYRE_TYPE MID
:CAR_BRAKE_TYPE road
:CAR_BODY_TYPE coupe_body
:CAR_SETUP_TYPE coupe_setup
:END
"""


# Two brakes, which the cars name (COUPE in lower case, as the brake lookup compares). brakes.html shows them with the
# cars that name them; the cars page links each car's brake there, and the analysis bundle packages brakes.json.
BRAKES = """:TYPE ROAD
:BRAKE_SPEED 5.0
:BRAKE_RADIUS 0.24 0.24
:BRAKE_MAX_FORCE 400.00 6000.00
:ADDITIONAL_BRAKING 11000.0
:TYPE TRACK
:BRAKE_SPEED 5.0
:BRAKE_RADIUS 0.22 0.22
:BRAKE_MAX_FORCE 500.00 6000.00
:ADDITIONAL_BRAKING 11000.0
:END
"""


# Two bodies, which the cars name (COUPE in lower case, as the body lookup compares). bodies.html shows them with the
# cars that name them; the cars page links each car's body there, and the analysis bundle packages bodies.json.
# ROADSTER_BODY declares DIMENSIONS as 0 0 0, so derive_body_dimensions recomputes it from the COLLISION_SPHERE line
# above; COUPE_BODY inherits ROADSTER_BODY, and so those values, and declares an AEROFOIL block, whose nested :TYPE does
# not start a record.
BODIES = """:TYPE ROADSTER_BODY
:OBJECT_3D_SHAPE ROADSTER
:BUMPER_HEIGHT 0.42, 0.42
:MASS BODYWORK 10.0 0.0 0.5 0.25
:COLLISION_SPHERE 0.0 0.5 0.0 0.3
:DIMENSIONS 0.0 0.0 0.0
:TYPE COUPE_BODY
:INHERIT_TYPE ROADSTER_BODY
:MODEL_CD_FACTOR 3.0
:AEROFOIL
        :TYPE REAR_SPOILER
        :POSITION -0.9 1.03 -1.3
        :POSITION 0.9 1.03 -1.3
        :POSITION 0.9 1.17 -2.25
        :POSITION -0.9 1.17 -2.25
:END
"""
# Two car setups, which the cars name (COUPE in lower case, as the setup lookup compares). setups.html shows them with
# the cars that name each, and the analysis bundle packages setups.json. ROADSTER_SETUP declares a GEARING_ARRAY block with its two
# rows and a MASS line; COUPE_SETUP inherits ROADSTER_SETUP and declares one mapped field.
SETUPS = """:CAR_TYPE ROADSTER_SETUP
:RELAXATION_LENGTH 0.75
:GEARING_ARRAY 2
	-1, -5.00
	0, 2.70
:BRAKE_DISTRIBUTION 0.80
:MASS BALLAST, 100.00, 0.00, 0.4, 1.0
:CAR_TYPE COUPE_SETUP
:INHERIT_TYPE ROADSTER_SETUP
:SUSPENSION_MIN_EXTENSION -0.675, -0.68
:END
"""


def write_game(root):
    """Write the seven text databases, with the demo's CRLF line ends, under root; return root.

    The engines include INDIGO's colon-less line, which the Open questions page requires, and every gearbox declares
    the nine mapped tags, which the Compare records page requires.
    """
    for stem, text in (("engines", QUESTION_ENGINES), ("gearboxes", COMPARE_GEARBOXES), ("tyres", TYRES),
                       ("cars", CARS), ("brakes", BRAKES), ("bodies", BODIES), ("setups", SETUPS)):
        path = root / DATABASES[stem]
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(text.replace("\n", "\r\n").encode("ascii"))
    return root


def write_analysis(root):
    """Copy the committed analysis inputs the pages need, with a synthetic PCG index; return root.

    The PCG index holds _loadbar and _loadbr2 with 1,024 extra bytes each, which the Open questions page requires.
    """
    shutil.copytree(REPO_ROOT / "analysis/selected", root / "selected")
    shutil.copytree(REPO_ROOT / "analysis/annotated", root / "annotated")
    for name in ("pe-metadata.json", "tags.json", "demo-file-manifest.json"):
        shutil.copyfile(REPO_ROOT / "analysis" / name, root / name)
    for name, data in (("pcg-index.json", question_pcg_index()), ("unpacked-manifest.json", question_manifest()),
                       ("verification.json", question_verification())):
        (root / name).write_text(json.dumps(data), encoding="utf-8")
    return root


def files_under(root):
    return sorted(path.relative_to(root).as_posix() for path in root.rglob("*") if path.is_file())


class ResearchTestCase(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.game = write_game(self.root / "game")
        self.analysis = write_analysis(self.root / "analysis")
        self.output = self.root / "site/research"

    def build(self, **kwargs):
        return build_research.build(self.game, self.output, self.analysis, revision="0123abcd", **kwargs)


class DemoManifestTests(ResearchTestCase):
    def test_the_compare_and_car_pages_check_against_the_demo_manifest(self):
        self.assertEqual(build_research.GAME_MANIFEST, "demo-file-manifest.json")
        calls = {}

        def recording(module, original):
            def build(*args, **kwargs):
                calls[module.__name__] = kwargs["manifest_path"]
                return original(*args, **kwargs)
            return build

        for module in (build_research.car_page, build_research.record_compare):
            patcher = mock.patch.object(module, "build", recording(module, module.build))
            patcher.start()
            self.addCleanup(patcher.stop)
        self.build()
        self.assertEqual(calls, {"car_page": self.analysis / "demo-file-manifest.json",
                                 "record_compare": self.analysis / "demo-file-manifest.json"})


class BuildTests(ResearchTestCase):
    def test_builds_a_self_contained_directory(self):
        self.assertEqual(self.build(), COUNTS)
        self.assertEqual(files_under(self.output), sorted((*PAGES, *EVIDENCE)))
        for relative in EVIDENCE:
            source = self.analysis / relative.removeprefix("evidence/")
            self.assertEqual((self.output / relative).read_bytes(), source.read_bytes(), relative)
        self.assertEqual(build_research.verify_research(self.output), sorted(PAGES))
        # Only the build's own directory is left beside the output: no staging directory, no parsed JSON.
        self.assertEqual([path.name for path in self.output.parent.iterdir()], ["research"])

    def test_every_page_has_the_notice_and_the_nav_bar(self):
        self.build()
        for page in PAGES:
            with self.subTest(page=page):
                text = (self.output / page).read_text(encoding="utf-8")
                self.assertEqual(text.count(rights_notice()), 1)
                self.assertLess(text.index("<nav>"), text.index(rights_notice()))
                self.assertLess(text.index(rights_notice()), text.index("<h1>"))
                nav = text[text.index("<nav>"):text.index("</nav>")]
                for other in PAGES:
                    self.assertIn("<strong>" if other == page else f'<a href="{other}">', nav)

    def test_evidence_links_point_inside_the_output(self):
        self.build()
        tyres = (self.output / "tyres.html").read_text(encoding="utf-8")
        for href in ("evidence/selected/tyre_table_accessors.asm", "evidence/selected/load_tyre_database.asm",
                     "evidence/selected/field-evidence.json"):
            self.assertIn(f'href="{href}"', tyres)
        pcg = (self.output / "pcg.html").read_text(encoding="utf-8")
        for href in ("evidence/pcg-index.json", "evidence/unpacked-manifest.json", "evidence/selected/build_pcg_view.asm"):
            self.assertIn(f'href="{href}"', pcg)
        for page in PAGES:
            self.assertNotIn('href="../', (self.output / page).read_text(encoding="utf-8"), page)

    def test_entrance_page_shows_counts_identity_and_scope(self):
        self.build()
        index = (self.output / INDEX_PAGE).read_text(encoding="utf-8")
        for text in ("3 cars", "7 engine records", "3 gearbox records", "3 gearboxes, 9 fields each; 7 engines, 20 fields each; 3 tyres, 9 scalar fields and 5 tables each", "3 tyre records", "2 collections, 5 graphics",
                     "25 annotated routines", "3 open questions",
                     f'SHA-256 <code>{PE["sha256"]}</code>', "<code>0123abcd</code>",
                     "Values are shown exactly as declared", "stays labelled unresolved"):
            self.assertIn(text, index)
        links = re.findall(r'<a href="([^"]+)">', index)
        for page in PAGES[1:]:
            self.assertIn(page, links)
        for relative in EVIDENCE:
            self.assertIn(relative, links)

    def test_entrance_page_answers_the_tyre_tables_question(self):
        self.build()
        index = (self.output / INDEX_PAGE).read_text(encoding="utf-8")
        start = index.index('<section id="tyre-tables">')
        answer = index[start:index.index("</section>", start)]
        self.assertLess(index.index("Values are shown exactly as declared"), start)
        self.assertLess(start, index.index("<h2>Pages</h2>"))
        text = " ".join(re.sub(r"<[^>]+>", " ", answer).split())
        self.assertIn("the 3 tyres split across 2 records: 1 from ROOT and 2 from MID", text)
        self.assertIn("Traced example: CHILD", text)
        self.assertIn("MID and CHILD read all five tables from the same records", text)
        # Every link in the answer names a page and id the build wrote.
        links = re.findall(r'href="([^"#]+)#([^"]+)"', answer)
        self.assertTrue(links)
        for page, fragment in links:
            self.assertIn(f'id="{fragment}"', (self.output / page).read_text(encoding="utf-8"), (page, fragment))

    def test_tyre_tables_answer_follows_the_tyre_data(self):
        # One more tyre inheriting MID changes the vertical load split the entrance page states.
        (self.game / DATABASES["tyres"]).write_bytes(
            TYRES.replace(":END", ":TYPE MORE\n:INHERIT_TYPE MID\n:END").replace("\n", "\r\n").encode("ascii"))
        self.assertEqual(self.build(), {**COUNTS, "tyres": 4, "compared_tyres": 4})
        text = " ".join(re.sub(r"<[^>]+>", " ", (self.output / INDEX_PAGE).read_text(encoding="utf-8")).split())
        self.assertIn("the 4 tyres split across 2 records: 1 from ROOT and 3 from MID", text)

    def test_tyre_data_without_an_example_or_pair_refuses_the_build(self):
        self.build()
        before = {name: (self.output / name).read_bytes() for name in files_under(self.output)}
        for old, new, message in ((":VERTICAL_LOAD\n0 2.0\n", "", "no worked example to trace"),
                                  (":WIDTH 0.125", ":WIDTH 0.25", "cannot show where the comparison ends")):
            with self.subTest(message=message):
                self.assertIn(old, TYRES)
                (self.game / DATABASES["tyres"]).write_bytes(
                    TYRES.replace(old, new).replace("\n", "\r\n").encode("ascii"))
                with self.assertRaisesRegex(ValueError, message):
                    self.build()
                self.assertEqual({name: (self.output / name).read_bytes() for name in files_under(self.output)},
                                 before)

    def test_entrance_page_answers_the_engine_torque_question(self):
        self.build()
        index = (self.output / INDEX_PAGE).read_text(encoding="utf-8")
        start = index.index('<section id="engine-torque-tables">')
        answer = index[start:index.index("</section>", start)]
        # It follows the tyre answer, before the page list, and leaves the tyre answer as it was.
        self.assertLess(index.index('<section id="tyre-tables">'), start)
        self.assertLess(start, index.index("<h2>Pages</h2>"))
        text = " ".join(re.sub(r"<[^>]+>", " ", answer).split())
        self.assertIn("Which engines share a torque table, and what do they declare differently?", text)
        # INDIGO's colon-less line sits on line 1410, so it is applied: INDIGO inherits DEFAULT_TRACK's zero fill.
        self.assertIn("Of the 4 inheriting engines, 0 declare their own TORQUE_ARRAY and 2 inherit one; 2 have no "
                      "TORQUE_ARRAY along its :INHERIT_TYPE path and keep the zero-filled slots. 3 of them inherit "
                      "through :INHERIT_TYPE , and INDIGO ( open question ) through its colon-less INHERIT_TYPE line 1410 "
                      ", applied on static instruction evidence : nothing has been run to confirm it.", text)
        self.assertIn("1 table is read by more than one engine, 3 engines in all", text)
        self.assertIn("BASE is counted among the readers of the shared tables", text)
        self.assertIn("Traced example: CHILD", text)
        self.assertIn("Where the comparison ends", text)
        # Every link in the answer names a page and id the build wrote: engine sections, declaration lines, the
        # torque-array row, routines, sites and INDIGO's open question.
        links = re.findall(r'href="([^"#]+)#([^"]+)"', answer)
        pages = {page for page, _ in links}
        self.assertEqual(pages, {"engines.html", "routines.html", "questions.html"})
        self.assertIn(("engines.html", "engine-CHILD-torque-array"), links)
        self.assertIn(("questions.html", "indigo"), links)
        for page, fragment in links:
            self.assertIn(f'id="{fragment}"', (self.output / page).read_text(encoding="utf-8"), (page, fragment))

    def test_removing_an_anchor_the_engine_answer_links_fails_verification(self):
        self.build()
        engines = self.output / "engines.html"
        engines.write_text(engines.read_text(encoding="utf-8").replace(' id="engine-CHILD-torque-array"', ""),
                           encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "engines.html#engine-CHILD-torque-array' names no id in engines.html"):
            build_research.verify_research(self.output)

    def test_car_page_links_records_routines_and_evidence_that_exist(self):
        self.build()
        cars = (self.output / "cars.html").read_text(encoding="utf-8")
        self.assertEqual(cars.count('<section class="car"'), 3)
        linked = set(re.findall(r'href="([a-z]+\.html)#([^"]+)"', cars))
        for page, fragment in linked:
            self.assertIn(f'id="{fragment}"', (self.output / page).read_text(encoding="utf-8"), (page, fragment))
        self.assertTrue({("engines.html", "engine-BASE"), ("engines.html", "engine-CHILD"),
                         ("gearboxes.html", "gearbox-ROAD"), ("gearboxes.html", "gearbox-RALLY"),
                         ("tyres.html", "tyre-ROOT"), ("tyres.html", "tyre-MID"), ("tyres.html", "tyre-CHILD"),
                         ("brakes.html", "brake-ROAD"), ("brakes.html", "brake-TRACK"),
                         ("bodies.html", "body-ROADSTER_BODY"), ("bodies.html", "body-COUPE_BODY"),
                         ("setups.html", "setup-ROADSTER_SETUP"), ("setups.html", "setup-COUPE_SETUP"),
                         ("routines.html", "site-00520ece"), ("routines.html", "site-00521102"), ("routines.html", "site-00520e5f"),
                         ("routines.html", "asm-load_car_database")} <= linked)
        self.assertEqual({page for page, _ in linked},
                         {"engines.html", "gearboxes.html", "tyres.html", "brakes.html", "bodies.html", "setups.html",
                          "routines.html"})
        for href in re.findall(r'href="(evidence/[^"]+)"', cars):
            self.assertTrue((self.output / href).is_file(), href)
        self.assertIn('href="evidence/selected/load_car_database.asm"', cars)
        index = (self.output / INDEX_PAGE).read_text(encoding="utf-8")
        self.assertIn('<tr><td><a href="cars.html">Cars</a></td>', index)

    def test_removing_a_record_anchor_the_car_page_links_fails_verification(self):
        self.build()
        tyres = self.output / "tyres.html"
        tyres.write_text(tyres.read_text(encoding="utf-8").replace(' id="tyre-MID"', ""), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "cars.html has a broken local link: 'tyres.html#tyre-MID' names no id "
                                                "in tyres.html"):
            build_research.verify_research(self.output)

    def test_a_dangling_car_reference_refuses_the_build_and_keeps_the_previous_output(self):
        self.build()
        before = {name: (self.output / name).read_bytes() for name in files_under(self.output)}
        path = self.game / DATABASES["cars"]
        path.write_bytes(path.read_bytes().replace(b":CAR_BACK_TYRE_TYPE MID", b":CAR_BACK_TYRE_TYPE GONE"))
        with self.assertRaisesRegex(ValueError, "'GONE' matches no tyres record"):
            self.build()
        self.assertEqual({name: (self.output / name).read_bytes() for name in files_under(self.output)}, before)

    def test_record_pages_list_the_cars_that_name_each_record(self):
        self.build()
        pages = {page: (self.output / page).read_text(encoding="utf-8") for page in PAGES}
        label = BYTE_CHECKED.replace("'", "&#x27;")
        expected = {("engines.html", "engine-BASE"): [("ROADSTER", "CAR_ENGINE_TYPE"), ("COUPE", "CAR_ENGINE_TYPE")],
                    ("engines.html", "engine-CHILD"): [("RALLY_CAR", "CAR_ENGINE_TYPE")],
                    ("gearboxes.html", "gearbox-ROAD"): [("ROADSTER", "CAR_GEARBOX_TYPE")],
                    ("gearboxes.html", "gearbox-RALLY"): [("RALLY_CAR", "CAR_GEARBOX_TYPE"),
                                                          ("COUPE", "CAR_GEARBOX_TYPE")],
                    ("gearboxes.html", "gearbox-TRACK"): [],
                    ("tyres.html", "tyre-ROOT"): [("ROADSTER", "CAR_FRONT_TYRE_TYPE")],
                    ("tyres.html", "tyre-MID"): [("ROADSTER", "CAR_BACK_TYRE_TYPE"), ("COUPE", "CAR_BACK_TYRE_TYPE")],
                    ("tyres.html", "tyre-CHILD"): [("RALLY_CAR", "CAR_FRONT_TYRE_TYPE"), ("COUPE", "CAR_FRONT_TYRE_TYPE"),
                                                   ("RALLY_CAR", "CAR_BACK_TYRE_TYPE")],
                    ("brakes.html", "brake-ROAD"): [("ROADSTER", "CAR_BRAKE_TYPE"), ("COUPE", "CAR_BRAKE_TYPE")],
                    ("brakes.html", "brake-TRACK"): [("RALLY_CAR", "CAR_BRAKE_TYPE")],
                    ("bodies.html", "body-ROADSTER_BODY"): [("ROADSTER", "CAR_BODY_TYPE")],
                    ("bodies.html", "body-COUPE_BODY"): [("RALLY_CAR", "CAR_BODY_TYPE"), ("COUPE", "CAR_BODY_TYPE")],
                    ("setups.html", "setup-ROADSTER_SETUP"): [("ROADSTER", "CAR_SETUP_TYPE")],
                    ("setups.html", "setup-COUPE_SETUP"): [("RALLY_CAR", "CAR_SETUP_TYPE"),
                                                           ("COUPE", "CAR_SETUP_TYPE")]}
        for (page, prefix), cars in expected.items():
            with self.subTest(page=page, record=prefix):
                text = pages[page]
                start = text.index(f'<h3 id="{prefix}-used-by">')
                block = text[start:text.index("<h3>", start + 1)]
                self.assertEqual(re.findall(r'href="cars\.html#car-(\w+)">\1</a></td><td><a href="cars\.html#'
                                            r'car-store-(\w+)"><code>\2</code></a></td><td><span class="label">'
                                            + re.escape(label), block), cars)
                if not cars:
                    self.assertIn("Not named by any car", block)
        # Every engine section has the block; the ones no car names say so.
        self.assertEqual(pages["engines.html"].count("-used-by\">Used by cars</h3>"), COUNTS["engines"])
        self.assertEqual(pages["engines.html"].count("<p>Not named by any car in"), COUNTS["engines"] - 2)
        # Every cars.html link the record and compare pages carry names an id there.
        cars = pages["cars.html"]
        for page in ("engines.html", "gearboxes.html", "tyres.html", "brakes.html", "bodies.html", "setups.html",
                     "compare.html"):
            fragments = set(re.findall(r'href="cars\.html#([^"]+)"', pages[page]))
            self.assertTrue(fragments or page == "compare.html", page)
            for fragment in fragments:
                self.assertIn(f'id="{fragment}"', cars, (page, fragment))
        compare = pages["compare.html"]
        self.assertEqual(compare.count("<th>Used by cars"), 6)
        self.assertIn('<td class="num"><a href="brakes.html#brake-ROAD-used-by">2</a></td>', compare)
        self.assertIn('<td class="num"><a href="brakes.html#brake-TRACK-used-by">1</a></td>', compare)
        self.assertEqual(len(re.findall(r'<tr id="compare-brake-\w+">', compare)), COUNTS["compared_brakes"])
        self.assertEqual(len(re.findall(r'<tr id="compare-body-\w+">', compare)), COUNTS["compared_bodies"])
        self.assertIn('<td class="num"><a href="bodies.html#body-COUPE_BODY-used-by">', compare)
        self.assertEqual(len(re.findall(r'<tr id="compare-setup-\w+">', compare)), COUNTS["compared_setups"])
        self.assertIn('<td class="num"><a href="setups.html#setup-COUPE_SETUP-used-by">', compare)
        self.assertIn('<td>front <a href="tyres.html#tyre-CHILD-used-by">2</a><br>back '
                      '<a href="tyres.html#tyre-CHILD-used-by">1</a></td>', compare)
        self.assertIn('<td class="num"><a href="gearboxes.html#gearbox-TRACK-used-by">0</a></td>', compare)

    def test_brake_page_links_its_routine_files_and_sites_on_the_routines_page(self):
        self.build()
        brakes = (self.output / "brakes.html").read_text(encoding="utf-8")
        routines = (self.output / "routines.html").read_text(encoding="utf-8")
        self.assertEqual(brakes.count('<section class="record" id="brake-'), 2)
        self.assertEqual(re.findall(r'<tr id="brake-store-(\w+)">', brakes),
                         ["BRAKE_SPEED", "BRAKE_RADIUS", "BRAKE_MAX_FORCE", "ADDITIONAL_BRAKING"])
        fragments = set(re.findall(r'href="routines\.html#([^"]+)"', brakes))
        self.assertTrue({"asm-load_brake_database", "asm-copy_brake_record", "asm-find_brake_record",
                         "site-0052091e", "site-00520948"} <= fragments)
        for fragment in fragments:
            self.assertIn(f'id="{fragment}"', routines, fragment)
        # The brake routines are not annotated, so the page links no routine section of theirs.
        self.assertFalse({fragment for fragment in fragments if not fragment.startswith(("asm-", "site-"))})
        index = (self.output / INDEX_PAGE).read_text(encoding="utf-8")
        self.assertIn('<tr><td><a href="brakes.html">Brakes</a></td>', index)
        self.assertIn("2 brake records", index)
        (self.output / "routines.html").write_text(routines.replace('id="asm-find_brake_record"', ""), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "brakes.html has a broken local link: 'routines.html#asm-find_brake_record' "
                                                "names no id in routines.html"):
            build_research.verify_research(self.output)

    def test_body_page_links_its_routine_files_and_sites_on_the_routines_page(self):
        self.build()
        bodies = (self.output / "bodies.html").read_text(encoding="utf-8")
        routines = (self.output / "routines.html").read_text(encoding="utf-8")
        self.assertEqual(bodies.count('<section class="record" id="body-'), 2)
        self.assertEqual(re.findall(r'<tr id="body-store-(\w+)">', bodies),
                         ["GENERIC_BODY_FLAG", "OPEN_TOP", "BUMPER_HEIGHT", "MODEL_CD_FACTOR", "MODEL_DOWNFORCE_FACTOR",
                          "DIMENSIONS", "OBJECT_3D_SHAPE"])
        self.assertEqual(re.findall(r'<tr id="body-list-(\w+)">', bodies), ["MASS", "COLLISION_SPHERE", "AEROFOIL"])
        fragments = set(re.findall(r'href="routines\.html#([^"]+)"', bodies))
        self.assertTrue({"asm-load_body_database", "asm-copy_body_record", "asm-find_body_record",
                         "asm-derive_body_dimensions", "site-0051ff54", "site-0051fa21"} <= fragments)
        for fragment in fragments:
            self.assertIn(f'id="{fragment}"', routines, fragment)
        self.assertFalse({fragment for fragment in fragments if not fragment.startswith(("asm-", "site-"))})
        # The written tokens survive, ROADSTER_BODY's zero DIMENSIONS is recomputed from its COLLISION_SPHERE line,
        # and COUPE_BODY's effective DIMENSIONS is that recomputed value, copied from ROADSTER_BODY's line.
        roadster = bodies[bodies.index('id="body-ROADSTER_BODY"'):bodies.index('id="body-COUPE_BODY"')]
        self.assertIn('<span class="num">0.42, 0.42</span>', roadster)
        self.assertIn('recomputed by <code>derive_body_dimensions</code>', roadster)
        self.assertIn('<a href="#body-ROADSTER_BODY-line-5">5</a>', roadster)
        coupe = bodies[bodies.index('<section class="record" id="body-COUPE_BODY"'):]
        effective = coupe[coupe.index('id="body-COUPE_BODY-effective"'):]
        dimensions = effective[effective.index('href="#body-store-DIMENSIONS"'):]
        dimensions = dimensions[:dimensions.index("</tr>")]
        self.assertIn("recomputed by <code>derive_body_dimensions</code>", dimensions)
        self.assertIn('copied from <a href="#body-ROADSTER_BODY-line-6">ROADSTER_BODY line 6</a>', dimensions)
        index = (self.output / INDEX_PAGE).read_text(encoding="utf-8")
        self.assertIn('<tr><td><a href="bodies.html">Bodies</a></td>', index)
        self.assertIn("2 body records", index)
        (self.output / "routines.html").write_text(routines.replace('id="asm-derive_body_dimensions"', ""),
                                                   encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "bodies.html has a broken local link: "
                                                "'routines.html#asm-derive_body_dimensions' names no id in routines.html"):
            build_research.verify_research(self.output)

    def test_setup_page_links_its_routine_files_and_sites_and_the_cars_page_links_it(self):
        self.build()
        setups = (self.output / "setups.html").read_text(encoding="utf-8")
        routines = (self.output / "routines.html").read_text(encoding="utf-8")
        self.assertEqual(setups.count('<section class="record" id="setup-'), 2)
        self.assertEqual(len(re.findall(r'<tr id="setup-store-(\w+)">', setups)), 20)
        fragments = set(re.findall(r'href="routines\.html#([^"]+)"', setups))
        self.assertTrue({"asm-load_setup_database", "asm-copy_setup_record", "asm-find_setup_record",
                         "site-005241e8", "site-005243fd"} <= fragments)
        for fragment in fragments:
            self.assertIn(f'id="{fragment}"', routines, fragment)
        self.assertFalse({fragment for fragment in fragments if not fragment.startswith(("asm-", "site-"))})
        # The written tokens survive, each GEARING_ARRAY row on its own line, and COUPE_SETUP's inheritance is
        # labelled unresolved.
        roadster = setups[setups.index('id="setup-ROADSTER_SETUP"'):setups.index('<section class="record" id="setup-COUPE')]
        self.assertIn('<tr id="setup-ROADSTER_SETUP-line-4"><td>4</td><td>(<code>:GEARING_ARRAY</code> row 1)</td>'
                      '<td><span class="num">-1, -5.00</span></td></tr>', roadster)
        self.assertIn('<span class="num">BALLAST, 100.00, 0.00, 0.4, 1.0</span>', roadster)
        coupe = setups[setups.index('<section class="record" id="setup-COUPE_SETUP"'):]
        self.assertIn('<span class="label">unresolved</span>: <code>:INHERIT_TYPE</code> '
                      '<a href="#setup-ROADSTER_SETUP">ROADSTER_SETUP</a>', coupe)
        # Every car's CAR_SETUP_TYPE links to its setup's section.
        cars = (self.output / "cars.html").read_text(encoding="utf-8")
        self.assertEqual(sorted(set(re.findall(r'href="setups\.html#(setup-\w+)"', cars))),
                         ["setup-COUPE_SETUP", "setup-ROADSTER_SETUP"])
        self.assertIn('<tr id="car-store-CAR_SETUP_TYPE">', cars)
        index = (self.output / INDEX_PAGE).read_text(encoding="utf-8")
        self.assertIn('<tr><td><a href="setups.html">Setups</a></td>', index)
        self.assertIn("2 setup records", index)
        (self.output / "setups.html").write_text(setups.replace(' id="setup-COUPE_SETUP"', ""), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "cars.html has a broken local link: 'setups.html#setup-COUPE_SETUP' "
                                                "names no id in setups.html"):
            build_research.verify_research(self.output)
        (self.output / "setups.html").unlink()
        with self.assertRaisesRegex(ValueError, "setups.html is missing"):
            build_research.verify_research(self.output)

    def test_a_reference_the_loader_evidence_does_not_check_is_declared_by_name_on_the_record_pages(self):
        path = self.analysis / "selected/field-evidence.json"
        evidence = json.loads(path.read_text(encoding="utf-8"))
        path.write_text(json.dumps([site for site in evidence if site["va"] != BACK_TYRE_STORE]), encoding="utf-8")
        self.build()
        tyres = (self.output / "tyres.html").read_text(encoding="utf-8")
        mid = tyres[tyres.index('<h3 id="tyre-MID-used-by">'):]
        mid = mid[:mid.index("<h3>", 1)]
        self.assertIn(f'<span class="label">{DECLARED}</span>', mid)
        self.assertNotIn("byte-checked)", mid)
        root = tyres[tyres.index('<h3 id="tyre-ROOT-used-by">'):]
        self.assertIn("resolved by the loader&#x27;s lookup (byte-checked)", root[:root.index("<h3>", 1)])

    def test_engine_data_without_a_shared_torque_table_refuses_the_build(self):
        self.build()
        before = {name: (self.output / name).read_bytes() for name in files_under(self.output)}
        table = ":TORQUE_ARRAY\n0 100.5\n1000 200.5\n2000 150.5\n"
        self.assertIn(table, QUESTION_ENGINES)
        # Blank lines in its place keep INDIGO's colon-less line on 1410, where it is applied.
        (self.game / DATABASES["engines"]).write_bytes(
            QUESTION_ENGINES.replace(table, "\n" * 4).replace("\n", "\r\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "#engine-torque-tables answer has no shared torque table"):
            self.build()
        self.assertEqual({name: (self.output / name).read_bytes() for name in files_under(self.output)}, before)

    def test_entrance_page_answers_which_cars_share_a_record(self):
        self.build()
        index = (self.output / INDEX_PAGE).read_text(encoding="utf-8")
        start = index.index('<section id="car-shared-records">')
        answer = index[start:index.index("</section>", start)]
        # It follows the two other answers, before the page list, and leaves them as they were.
        self.assertLess(index.index('<section id="engine-torque-tables">'), start)
        self.assertLess(start, index.index("<h2>Pages</h2>"))
        text = " ".join(re.sub(r"<[^>]+>", " ", answer).split())
        self.assertIn("Which cars share an engine, gearbox or tyre record?", text)
        self.assertIn("The 3 cars in DATA/ASCII/CARS/CARDATA.DAT name 2 engines, 2 gearboxes, 2 front tyres and 2 back "
                      "tyres.", text)
        self.assertIn("Traced example: BASE", text)
        self.assertIn("ROADSTER names it on line 2 : :CAR_ENGINE_TYPE BASE , and COUPE on line 21 :", text)
        self.assertIn(":CAR_PERFORMANCE AGILITY 0.5 ( line 7 ) none", text)
        # Every link names a page and id the build wrote: verify_research() checked them, and these are the ones the
        # answer must carry.
        links = set(re.findall(r'href="([^"#]+)#([^"]+)"', answer))
        self.assertEqual({page for page, _ in links}, {"cars.html", "engines.html", "gearboxes.html", "tyres.html",
                                                       "routines.html"})
        for link in (("cars.html", "car-ROADSTER-line-2"), ("cars.html", "car-COUPE-line-21"),
                     ("cars.html", "car-store-CAR_ENGINE_TYPE"), ("routines.html", "site-00520ece"),
                     ("engines.html", "engine-BASE"), ("engines.html", "engine-BASE-used-by"),
                     ("gearboxes.html", "gearbox-RALLY-used-by"), ("tyres.html", "tyre-MID-used-by")):
            self.assertIn(link, links)
        for page, fragment in links:
            self.assertIn(f'id="{fragment}"', (self.output / page).read_text(encoding="utf-8"), (page, fragment))

    def test_car_data_without_a_shared_record_refuses_the_build(self):
        self.build()
        before = {name: (self.output / name).read_bytes() for name in files_under(self.output)}
        coupe = CARS[CARS.index(":CAR_TYPE COUPE"):CARS.index(":END")]
        (self.game / DATABASES["cars"]).write_bytes(CARS.replace(coupe, "").replace("\n", "\r\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "#car-shared-records answer has no shared record to show"):
            self.build()
        self.assertEqual({name: (self.output / name).read_bytes() for name in files_under(self.output)}, before)

    def test_entrance_page_answers_which_cars_run_which_tyres(self):
        self.build()
        index = (self.output / INDEX_PAGE).read_text(encoding="utf-8")
        start = index.index('<section id="car-tyre-roots">')
        answer = index[start:index.index("</section>", start)]
        # It follows the three other answers, before the page list.
        self.assertLess(index.index('<section id="car-shared-records">'), start)
        self.assertLess(start, index.index("<h2>Pages</h2>"))
        text = " ".join(re.sub(r"<[^>]+>", " ", answer).split())
        self.assertIn("Which cars run road, offroad or track tyres?", text)
        self.assertIn("for the front tyres ( CAR_FRONT_TYRE_TYPE ), 3 cars end at ROOT ; for the back tyres "
                      "( CAR_BACK_TYRE_TYPE ), 3 cars end at ROOT .", text)
        self.assertIn("None of the 3 cars: each car's front and back tyre chains end at the same root.", text)
        # ROADSTER names ROOT at the front, so its back tyre MID is the first that inherits.
        self.assertIn("Traced example: ROADSTER's back tyre", text)
        links = set(re.findall(r'href="([^"#]*)#([^"]+)"', answer))
        self.assertEqual({page for page, _ in links}, {"", "cars.html", "tyres.html", "routines.html"})
        for link in (("cars.html", "car-ROADSTER-line-5"), ("cars.html", "car-store-CAR_BACK_TYRE_TYPE"),
                     ("tyres.html", "tyre-MID"), ("tyres.html", "tyre-MID-VERTICAL_LOAD"),
                     ("routines.html", "site-00523b3a"), ("routines.html", "fr3_copy_tyre_scalar_fields"),
                     ("", "tyre-tables")):
            self.assertIn(link, links)
        for page, fragment in links:
            self.assertIn(f'id="{fragment}"', (self.output / (page or INDEX_PAGE)).read_text(encoding="utf-8"),
                          (page, fragment))

    def test_car_data_without_an_inheriting_tyre_refuses_the_build(self):
        self.build()
        before = {name: (self.output / name).read_bytes() for name in files_under(self.output)}
        text = re.sub(r":CAR_(FRONT|BACK)_TYRE_TYPE \w+", r":CAR_\1_TYRE_TYPE ROOT", CARS)
        (self.game / DATABASES["cars"]).write_bytes(text.replace("\n", "\r\n").encode("ascii"))
        with self.assertRaisesRegex(ValueError, "#car-tyre-roots answer has no traced example"):
            self.build()
        self.assertEqual({name: (self.output / name).read_bytes() for name in files_under(self.output)}, before)

    def test_routines_page_links_its_copied_evidence(self):
        self.build()
        routines = (self.output / "routines.html").read_text(encoding="utf-8")
        for href in ("evidence/annotated/status.json", "evidence/annotated/selected.c",
                     "evidence/selected/field-evidence.json", *ASM):
            self.assertIn(f'href="{href}"', routines)
        self.assertEqual(routines.count('<section class="routine"'), 25)
        self.assertEqual(routines.count('<tr class="site"'), 2671)
        self.assertIn('<a href="index.html">Explore findings</a>', routines)
        # Each routine's anchor is a real id: verify_research() accepts a deep link to it from another page.
        index = self.output / INDEX_PAGE
        index.write_text(index.read_text(encoding="utf-8").replace(
            "</body>", '<a href="routines.html#fr3_load_tyre_database">x</a></body>'), encoding="utf-8")
        build_research.verify_research(self.output)

    def test_record_pages_link_routine_sections_and_site_rows(self):
        self.build()
        routines = (self.output / "routines.html").read_text(encoding="utf-8")
        ids = set(re.findall(r'id="([^"]+)"', routines))
        linked = {}
        for page in ("tyres.html", "engines.html", "gearboxes.html"):
            text = (self.output / page).read_text(encoding="utf-8")
            linked[page] = set(re.findall(r'href="routines\.html#([^"]+)"', text))
            self.assertTrue(linked[page], page)
            self.assertEqual(linked[page] - ids, set(), page)
        self.assertTrue({"fr3_load_tyre_database", "fr3_copy_tyre_scalar_fields", "fr3_get_tyre_longitudinal_table",
                         "fr3_get_tyre_lateral_table", "fr3_get_tyre_vertical_load", "fr3_get_tyre_camber_thrust",
                         "fr3_get_tyre_sound_info"} <= linked["tyres.html"])
        sites = {fragment for fragment in linked["tyres.html"] if fragment.startswith("site-")}
        # The tables' accessor and loader sites, and the scalar sections' store, INHERIT_TYPE call and copy sites.
        scalar = {int(site, 16) for entry in TYRE_SCALAR_STORES.values()
                  for site in [*(va for vas in entry["offsets"].values() for va in vas),
                               *entry.get("scale_sites", {}).values()]}
        copies = {site["va"] for site in json.loads((REPO_ROOT / "analysis/selected/field-evidence.json").read_text())
                  if SCALAR_COPY_SPAN[0] <= site["va"] < SCALAR_COPY_SPAN[1] and site["bytes"] != "c3"}
        self.assertEqual(len(copies), 22)
        self.assertEqual(sites, {f"site-{va:08x}" for group in (*ACCESSOR_SITES.values(), *LOADER_SITES.values(),
                                                                 scalar, {SCALAR_COPY_CALL}, copies)
                                 for va in group})
        # The engine page also links each effective-fields row's store sites, the conditions on +0x2c, the INHERIT_TYPE
        # copy call and the torque table's zero fill and MAX_RPM read.
        self.assertEqual(linked["engines.html"], {"fr3_load_engine_database", "fr3_copy_engine_record",
                                                  *(f"site-{va:08x}" for va in record_dossier.engine_site_vas())})
        # The gearbox page links each tag's compare, selecting jg, reader, table or conversion and store sites, and the
        # INHERIT_TYPE copy call.
        self.assertEqual(linked["gearboxes.html"], {"fr3_load_gearbox_database", "fr3_copy_gearbox_record",
                                                    *(f"site-{va:08x}" for va in record_dossier.gearbox_site_vas())})
        self.assertEqual(len(record_dossier.gearbox_site_vas()), 39)

    def test_renamed_linked_routine_refuses_the_build_and_keeps_the_previous_output(self):
        self.build()
        before = {name: (self.output / name).read_bytes() for name in files_under(self.output)}
        # Renamed consistently in status.json and selected.c, so the routines page alone would still build.
        for relative, old, new in (("annotated/status.json", '"fr3_copy_engine_record"', '"fr3_renamed"'),
                                   ("annotated/selected.c", "/* 00522c80 fr3_copy_engine_record */",
                                    "/* 00522c80 fr3_renamed */")):
            path = self.analysis / relative
            text = path.read_text(encoding="utf-8")
            self.assertIn(old, text)
            path.write_text(text.replace(old, new), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "status.json labels entry VA 0x00522c80, the engine copy routine this "
                                                "page links to, 'fr3_renamed', not 'fr3_copy_engine_record'"):
            self.build()
        self.assertEqual({name: (self.output / name).read_bytes() for name in files_under(self.output)}, before)

    def test_routine_refusal_keeps_the_previous_output(self):
        self.build()
        before = {name: (self.output / name).read_bytes() for name in files_under(self.output)}
        selected_c = self.analysis / "annotated/selected.c"
        selected_c.write_text(selected_c.read_text(encoding="utf-8").replace(
            "/* 00523820 fr3_load_tyre_database */", "/* 00523820 fr3_renamed */"), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "fr3_load_tyre_database in status.json but fr3_renamed in selected.c"):
            self.build()
        self.assertEqual({name: (self.output / name).read_bytes() for name in files_under(self.output)}, before)

    def test_counts_come_from_the_inputs(self):
        (self.game / DATABASES["gearboxes"]).write_bytes(
            COMPARE_GEARBOXES.replace(":END", COMPARE_GEARBOXES[COMPARE_GEARBOXES.index(":TYPE TRACK"):
                                                                COMPARE_GEARBOXES.index("\n\n:TYPE RALLY")]
                                      .replace("TRACK", "EXTRA") + "\n:END").encode("ascii"))
        (self.analysis / "pcg-index.json").write_text(json.dumps(question_pcg_index()[1:]), encoding="utf-8")
        (self.analysis / "verification.json").write_text(
            json.dumps({"pcg_collections_verified": 1, "pcg_entries_verified": 3}), encoding="utf-8")
        self.assertEqual(self.build(), {**COUNTS, "gearboxes": 4, "compared_gearboxes": 4, "pcg_collections": 1,
                                        "pcg_graphics": 3})
        index = (self.output / INDEX_PAGE).read_text(encoding="utf-8")
        self.assertIn("4 gearbox records", index)
        self.assertIn("4 gearboxes, 9 fields each", index)
        self.assertIn("1 collections, 3 graphics", index)

    def test_replaces_a_previous_build(self):
        self.build()
        (self.output / "tyres.html").write_text("stale", encoding="utf-8")
        self.build()
        self.assertIn(rights_notice(), (self.output / "tyres.html").read_text(encoding="utf-8"))

    def test_refuses_to_replace_a_directory_it_did_not_write(self):
        self.output.mkdir(parents=True)
        (self.output / "notes.txt").write_text("keep me", encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "holds files build_research.py does not write: notes.txt"):
            self.build()
        self.assertEqual(files_under(self.output), ["notes.txt"])

    def test_refuses_to_replace_unknown_files_below_the_top_level(self):
        self.build()
        cases = (("evidence/notes.txt", "file"), ("evidence/selected/extra", "dir"), ("tyres.html", "dir"),
                 ("evidence/pcg-index.json", "dir"), ("index.html", "symlink"))
        for relative, kind in cases:
            with self.subTest(relative=relative, kind=kind):
                self.build()
                path = self.output / relative
                if path.exists():
                    path.unlink()
                if kind == "file":
                    path.write_text("keep me", encoding="utf-8")
                elif kind == "dir":
                    path.mkdir()
                else:
                    path.symlink_to(self.output / "tyres.html")
                with self.assertRaisesRegex(ValueError, f"does not write: {re.escape(relative)}"):
                    self.build()
                self.assertTrue(path.exists() or path.is_symlink())
                shutil.rmtree(self.output)

    def test_failed_build_leaves_no_output_or_staging(self):
        (self.game / DATABASES["tyres"]).unlink()
        with self.assertRaises(OSError):
            self.build()
        self.assertEqual(list(self.output.parent.iterdir()), [])

    def test_failed_build_keeps_the_previous_output(self):
        self.build()
        before = {name: (self.output / name).read_bytes() for name in files_under(self.output)}
        (self.analysis / "verification.json").write_text(json.dumps({**question_verification(), "pcg_entries_verified": 9}))
        with self.assertRaisesRegex(ValueError, "verification.json verified 9"):
            self.build()
        self.assertEqual({name: (self.output / name).read_bytes() for name in files_under(self.output)}, before)
        self.assertEqual([path.name for path in self.output.parent.iterdir()], ["research"])

    def test_missing_game_directory(self):
        with self.assertRaisesRegex(ValueError, "Game directory does not exist: .*acquire_demo.py"):
            build_research.build(self.root / "absent", self.output, self.analysis)
        self.assertFalse(self.output.parent.exists())


class VerifierTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.directory = tempfile.TemporaryDirectory()
        root = Path(cls.directory.name)
        cls.built = root / "research"
        build_research.build(write_game(root / "game"), cls.built, write_analysis(root / "analysis"), revision="0123abcd")

    @classmethod
    def tearDownClass(cls):
        cls.directory.cleanup()

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name) / "research"
        shutil.copytree(self.built, self.root)

    def edit(self, page, old, new):
        path = self.root / page
        text = path.read_text(encoding="utf-8")
        self.assertIn(old, text)
        path.write_text(text.replace(old, new, 1), encoding="utf-8")

    def reject(self, fragment):
        with self.assertRaises(ValueError) as caught:
            build_research.verify_research(self.root)
        self.assertIn(fragment, str(caught.exception))

    def test_accepts_the_built_directory(self):
        self.assertEqual(build_research.verify_research(self.root), sorted(PAGES))

    def test_missing_page(self):
        (self.root / "pcg.html").unlink()
        self.reject("pcg.html is missing")

    def test_missing_notice(self):
        # verify_research checks every page's notice in one loop: the entrance page and one generated page suffice.
        for page in ("index.html", "tyres.html"):
            with self.subTest(page=page):
                self.setUp()
                self.edit(page, rights_notice(), "")
                self.reject(f"{page} lacks the rights-holder notice")

    def test_notice_without_its_credit_or_links(self):
        self.edit("tyres.html", RIGHTS_CREDIT, "Ford Racing 3 demo")
        self.edit("engines.html", f'href="{DEMO_PAGE}"', 'href="#"')
        self.edit("pcg.html", f'href="{ISSUES_PAGE}"', 'href="#"')
        self.reject(f"tyres.html: the rights-holder notice lacks the credit: {RIGHTS_CREDIT}")
        self.reject(f"engines.html: the rights-holder notice lacks a link to {DEMO_PAGE}")
        self.reject(f"pcg.html: the rights-holder notice lacks a link to {ISSUES_PAGE}")

    def test_notice_after_the_main_content(self):
        self.edit("gearboxes.html", rights_notice(), "")
        self.edit("gearboxes.html", "</body>", rights_notice() + "</body>")
        self.reject("gearboxes.html: the rights-holder notice must come before the main content")

    def test_script(self):
        self.edit("index.html", "</body>", "<script>alert(1)</script></body>")
        self.reject("index.html contains a <script>")
        self.setUp()
        self.edit("tyres.html", "</body>", '<SCRIPT src="evidence/pcg-index.json"></SCRIPT></body>')
        self.reject("tyres.html contains a <script>")

    def test_broken_local_links(self):
        (self.root / "evidence/selected/field-evidence.json").unlink()
        self.reject("tyres.html has a broken local link: 'evidence/selected/field-evidence.json'")
        self.setUp()
        # A link that leaves the output fails even when its target exists.
        self.edit("pcg.html", 'href="evidence/pcg-index.json"', f'href="../{self.root.name}2/x.json"')
        (self.root.parent / f"{self.root.name}2").mkdir()
        (self.root.parent / f"{self.root.name}2/x.json").write_text("{}")
        self.reject(f"pcg.html has a broken local link: '../{self.root.name}2/x.json'")
        self.setUp()
        self.edit("engines.html", 'href="#engine-BASE"', 'href="#engine-NOPE"')
        self.reject("engines.html has a broken local link: '#engine-NOPE' names no id in engines.html")
        self.setUp()
        self.edit("index.html", 'href="tyres.html"', 'href="tyres.html#tyre-NOPE"')
        self.reject("index.html has a broken local link: 'tyres.html#tyre-NOPE' names no id in tyres.html")
        self.setUp()
        (self.root / "evidence/selected/fill_memory.asm").unlink()
        self.reject("routines.html has a broken local link: 'evidence/selected/fill_memory.asm'")
        self.setUp()
        self.edit("routines.html", 'href="#fr3_read_float"', 'href="#fr3_nope"')
        self.reject("routines.html has a broken local link: '#fr3_nope' names no id in routines.html")

    def test_record_page_links_to_a_missing_routines_fragment(self):
        for page, old, new in (("engines.html", "routines.html#fr3_copy_engine_record", "routines.html#fr3_nope"),
                               ("gearboxes.html", "routines.html#fr3_load_gearbox_database", "routines.html#fr3_nope"),
                               ("tyres.html", "routines.html#fr3_get_tyre_sound_info", "routines.html#fr3_nope"),
                               ("tyres.html", "routines.html#site-00523f10", "routines.html#site-00000000")):
            with self.subTest(page=page, new=new):
                self.setUp()
                self.edit(page, f'href="{old}"', f'href="{new}"')
                self.reject(f"{page} has a broken local link: '{new}' names no id in routines.html")
        # The anchor goes missing on the routines page instead.
        self.setUp()
        self.edit("routines.html", 'id="site-00523f10"', 'id="site-gone"')
        self.reject("tyres.html has a broken local link: 'routines.html#site-00523f10' names no id in routines.html")

    def test_tyre_tables_answer_links_a_missing_anchor(self):
        for page, anchor in (("tyres.html", "tyre-MID-line-21"), ("tyres.html", "tyre-CHILD-VERTICAL_LOAD"),
                             ("routines.html", "site-005239a9"), ("routines.html", "fr3_get_tyre_vertical_load")):
            with self.subTest(anchor=anchor):
                self.setUp()
                self.edit(page, f'id="{anchor}"', 'id="gone"')
                self.reject(f"index.html has a broken local link: '{page}#{anchor}' names no id in {page}")

    def test_compare_page_links_a_missing_gearbox_page_anchor(self):
        # A declaration row and a store-table row on the gearbox page, each linked from the Compare records page.
        for anchor in ("gearbox-TRACK-line-14", "gearbox-store-ANTI_WHEELSKID"):
            with self.subTest(anchor=anchor):
                self.setUp()
                self.edit("gearboxes.html", f'id="{anchor}"', 'id="gone"')
                self.reject(f"compare.html has a broken local link: 'gearboxes.html#{anchor}' names no id in "
                            "gearboxes.html")

    def test_compare_page_links_a_missing_engine_page_anchor(self):
        # A declaration row, a store-table row and an effective TORQUE_ARRAY row on the engine page, each linked from
        # the Compare records page's engine section.
        for anchor in ("engine-BASE-line-2", "engine-store-TURBO_MASS", "engine-CHILD-torque-array"):
            with self.subTest(anchor=anchor):
                self.setUp()
                self.edit("engines.html", f'id="{anchor}"', 'id="gone"')
                self.reject(f"compare.html has a broken local link: 'engines.html#{anchor}' names no id in "
                            "engines.html")

    def test_compare_page_links_a_missing_tyre_page_anchor(self):
        # A declaration row, a store-table row and a per-table row on the tyre page, each linked from the Compare
        # records page's tyre section.
        for anchor in ("tyre-ROOT-line-2", "tyre-store-RADIUS", "tyre-CHILD-VERTICAL_LOAD"):
            with self.subTest(anchor=anchor):
                self.setUp()
                self.edit("tyres.html", f'id="{anchor}"', 'id="gone"')
                self.reject(f"compare.html has a broken local link: 'tyres.html#{anchor}' names no id in tyres.html")

    def test_compare_page_links_a_missing_brake_page_anchor(self):
        # A declaration row, a store-table row and a "Used by cars" block on the brake page, each linked from the
        # Compare records page's brake section.
        for anchor in ("brake-ROAD-line-2", "brake-store-BRAKE_RADIUS", "brake-TRACK-used-by"):
            with self.subTest(anchor=anchor):
                self.setUp()
                self.edit("brakes.html", f'id="{anchor}"', 'id="gone"')
                self.reject(f"compare.html has a broken local link: 'brakes.html#{anchor}' names no id in brakes.html")

    def test_compare_page_links_a_missing_body_page_anchor(self):
        # A declaration row, a store-table row, an "Effective fields" table, an element table and a "Used by cars"
        # block on the body page, each linked from the Compare records page's body section.
        for anchor in ("body-ROADSTER_BODY-line-6", "body-store-DIMENSIONS", "body-COUPE_BODY-effective",
                       "body-COUPE_BODY-list-AEROFOIL", "body-COUPE_BODY-used-by"):
            with self.subTest(anchor=anchor):
                self.setUp()
                self.edit("bodies.html", f'id="{anchor}"', 'id="gone"')
                self.reject(f"compare.html has a broken local link: 'bodies.html#{anchor}' names no id in bodies.html")

    def test_record_pages_link_a_missing_cars_page_anchor(self):
        # A car section and a car loader row on the cars page, each linked from the record pages' "Used by cars"
        # blocks and the compare page's counts link those blocks.
        for page, old, new in (("engines.html", "cars.html#car-ROADSTER", "cars.html#car-NOPE"),
                               ("tyres.html", "cars.html#car-store-CAR_BACK_TYRE_TYPE", "cars.html#car-store-NOPE")):
            with self.subTest(page=page, new=new):
                self.setUp()
                self.edit(page, f'href="{old}"', f'href="{new}"')
                self.reject(f"{page} has a broken local link: '{new}' names no id in cars.html")
        self.setUp()
        self.edit("cars.html", 'id="car-RALLY_CAR"', 'id="gone"')
        self.reject("gearboxes.html has a broken local link: 'cars.html#car-RALLY_CAR' names no id in cars.html")
        self.setUp()
        self.edit("gearboxes.html", 'id="gearbox-TRACK-used-by"', 'id="gone"')
        self.reject("compare.html has a broken local link: 'gearboxes.html#gearbox-TRACK-used-by' names no id in "
                    "gearboxes.html")

    def test_every_page_names_the_entrance_page_producer_revision(self):
        revision = "<dt>Producer revision</dt><dd><code>0123abcd</code>"
        self.edit("compare.html", revision, "<dt>Producer revision</dt><dd><code>fedc9876</code>")
        self.reject("compare.html names producer revision 'fedc9876', not the entrance page's '0123abcd'")
        self.setUp()
        self.edit("compare.html", revision, "<dt>Producer</dt><dd><code>0123abcd</code>")
        self.reject("compare.html names 0 producer revisions, not one")
        self.setUp()
        self.edit("pcg.html", "</body>", f"{revision}</code></dd></body>")
        self.reject("pcg.html names 2 producer revisions, not one")

    def test_external_resources(self):
        cases = (('<img src="https://example.com/x.png">', "links to an external resource: <img src="),
                 ('<link rel="stylesheet" href="//example.com/x.css">', "links to an external resource: <link href="),
                 ('<a href="https://example.com/">x</a>', "links to an external resource: <a href="),
                 (f'<a href="{DEMO_PAGE}">outside the notice</a>', "links to an external resource: <a href="),
                 ('<a href="javascript:alert(1)">x</a>', "links to an external resource: <a href="),
                 ('<img src="evidence/pcg-index.json">', "loads a resource: <img src="),
                 ('<div style="background: url(https://example.com/x.png)"></div>', "loads a resource from its CSS"))
        for markup, fragment in cases:
            with self.subTest(markup=markup):
                self.setUp()
                self.edit("pcg.html", "</body>", markup + "</body>")
                self.reject(f"pcg.html {fragment}")
        self.setUp()
        self.edit("tyres.html", "</style>", "@import 'https://example.com/x.css';</style>")
        self.reject("tyres.html loads a resource from its CSS")

    def test_files_the_build_does_not_write(self):
        # A page outside the five is never checked for the notice, so no extra file may sit in the directory.
        (self.root / "notes.html").write_text("<h1>no notice</h1>", encoding="utf-8")
        (self.root / "evidence/tyres.json").write_text("{}", encoding="utf-8")
        (self.root / "evidence/selected/link.asm").symlink_to(self.root / "evidence/selected/build_pcg_view.asm")
        self.reject("notes.html is not a file build_research.py writes")
        self.reject("evidence/tyres.json is not a file build_research.py writes")
        self.reject("evidence/selected/link.asm is not a file build_research.py writes")

    def test_a_written_file_replaced_by_a_symlink(self):
        target = self.root.parent / "outside.json"
        target.write_text("{}", encoding="utf-8")
        (self.root / "evidence/pcg-index.json").unlink()
        (self.root / "evidence/pcg-index.json").symlink_to(target)
        self.reject("evidence/pcg-index.json is not a file build_research.py writes")

    def test_reports_every_problem_at_once(self):
        self.edit("index.html", "</body>", "<script></script></body>")
        self.edit("tyres.html", rights_notice(), "")
        with self.assertRaises(ValueError) as caught:
            build_research.verify_research(self.root)
        self.assertIn("index.html contains a <script>", str(caught.exception))
        self.assertIn("tyres.html lacks the rights-holder notice", str(caught.exception))


class CommandTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def run_script(self, *args, script=SCRIPT):
        return subprocess.run([sys.executable, str(script), *args], capture_output=True, text=True, check=False,
                              timeout=120)

    def test_missing_committed_disassembly_file_is_refused(self):
        # A copy of the scripts and their inputs, run in a new process: a committed .asm file missing from the
        # working tree must stop the build, not drop out of the evidence and the routines page.
        copy_root = self.root / "copy"
        shutil.copytree(REPO_ROOT / "scripts", copy_root / "scripts", ignore=shutil.ignore_patterns("__pycache__"))
        write_analysis(copy_root / "analysis")
        (copy_root / "analysis/selected/fill_memory_body.asm").unlink()
        output = self.root / "research"
        result = self.run_script("--game", str(write_game(self.root / "game")), "--output", str(output),
                                 script=copy_root / "scripts/build_research.py")
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertIn("build_research.py: ", result.stderr)
        self.assertIn("fill_memory_body.asm", result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        self.assertFalse(output.exists())

    def test_builds_from_the_committed_analysis_files(self):
        output = self.root / "research"
        result = self.run_script("--game", str(write_game(self.root / "game")), "--output", str(output))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Wrote 12 verified pages", result.stdout)
        self.assertIn("3 cars, 7 engines (7 compared), 3 gearboxes (3 compared), 3 tyres (3 compared), 2 brakes (2 compared), 2 bodies (2 compared), 2 setups (2 compared), 62 PCG collections, 654 graphics, 25 routines and "
                      "3 open questions", result.stdout)
        self.assertEqual(files_under(output), sorted((*PAGES, *EVIDENCE)))
        self.assertIn("62 collections, 654 graphics", (output / INDEX_PAGE).read_text(encoding="utf-8"))

    def test_fails_loudly_without_the_demo(self):
        output = self.root / "research"
        result = self.run_script("--game", str(self.root / "absent"), "--output", str(output))
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("build_research.py: Game directory does not exist", result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        self.assertFalse(output.exists())

    def test_help_documents_flags_and_defaults(self):
        result = self.run_script("--help")
        self.assertEqual(result.returncode, 0)
        text = " ".join(result.stdout.split())
        self.assertRegex(text, r"--game .*default: [^)]*inputs/extracted/Program_Executable_Files\)")
        self.assertRegex(text, r"--output .*default: [^)]*artifacts/research\)")

    def test_notice_links_are_the_only_external_links(self):
        self.assertEqual(NOTICE_LINKS, (DEMO_PAGE, ISSUES_PAGE))


if __name__ == "__main__":
    unittest.main()
