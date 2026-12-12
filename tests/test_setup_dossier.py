"""Synthetic "Setups" page tests; these use no game data."""
from collections import Counter
import copy
import hashlib
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "scripts"))
from dossier_common import INDEX_PAGE, NOTICE_LINKS, PAGES, rights_notice
import setup_dossier
from text_database import (BYTE_CHECKED, DECLARED, REPO_ROOT, SETUP_COPY, SETUP_FIELD_STORES, SETUP_MAPPED_HANDLERS,
                           load_known_tags, parse_setups)

SCRIPT = REPO_ROOT / "scripts/setup_dossier.py"
KNOWN_TAGS = load_known_tags(REPO_ROOT / "analysis/tags.json")
PE = json.loads((REPO_ROOT / "analysis/pe-metadata.json").read_text())
EVIDENCE = json.loads((REPO_ROOT / "analysis/selected/field-evidence.json").read_text())
SELECTED = REPO_ROOT / "analysis/selected"
# ROAD declares its tags out of payload order, with a comment line, a GEARING_ARRAY of two rows, a MASS line and an
# untagged line; TRACK keeps 0.80 and 2.700 as written.
SETUPS = """// Setups for the setup page
:CAR_TYPE ROAD
:BRAKE_DISTRIBUTION 0.80
:RELAXATION_LENGTH 0.75

:GEARING_ARRAY 2
\t-1, -5.00
\t0, 2.70
:MASS BALLAST, 100.00, 0.00, 0.4, 1.0
/ F150 1998
:CAR_TYPE TRACK
:SUSPENSION_MIN_EXTENSION -0.675, -0.68
:GEARING_ARRAY 1
\t0, 2.700
:BRAKE_DISTRIBUTION 0.80
:END
"""
# TRACK inherits from ROAD, as three demo setups do.
INHERITING = SETUPS.replace(":CAR_TYPE TRACK\n", ":CAR_TYPE TRACK\n:INHERIT_TYPE ROAD\n")
# The cars' reverse index as text_database.car_usage() gives it: two cars name ROAD, none names TRACK.
USAGE = {"engines": {}, "gearboxes": {}, "tyres": {}, "brakes": {}, "bodies": {}, "setups": {
    "ROAD": [("ROADSTER", "CAR_SETUP_TYPE", BYTE_CHECKED), ("COUPE", "CAR_SETUP_TYPE", DECLARED)]}}
RELAXATION_STORE = 0x005241E8


def setups_json(text=SETUPS):
    return {"source": "DATA/ASCII/CARS/CARSETUP.DAT", "sha256": hashlib.sha256(text.encode()).hexdigest(),
            "records": parse_setups(text, KNOWN_TAGS)}


def section(page, name):
    start = page.index(f'<section class="record" id="setup-{name}">')
    return page[start:page.index("</section>", start)]


def store_row(page, tag):
    start = page.index(f'<tr id="setup-store-{tag}">')
    return page[start:page.index("</tr>", start)]


class Links(HTMLParser):
    def __init__(self, page):
        super().__init__()
        self.ids, self.hrefs, self.scripts = [], [], 0
        self.feed(page)

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "id" in attrs:
            self.ids.append(attrs["id"])
        if tag == "a":
            self.hrefs.append(attrs["href"])
        self.scripts += tag == "script"


class SetupDossierTestCase(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.output = self.root / "research" / setup_dossier.PAGE

    def write(self, name, data):
        path = self.root / name
        path.write_text(json.dumps(data), encoding="utf-8")
        return path

    def write_game(self, text=SETUPS):
        game_dir = self.root / "game"
        source = game_dir / "DATA/ASCII/CARS/CARSETUP.DAT"
        source.parent.mkdir(parents=True, exist_ok=True)
        source.write_text(text, encoding="utf-8")
        return game_dir

    def build(self, setups=None, evidence=EVIDENCE, selected=SELECTED, car_usage=None, **kwargs):
        count = setup_dossier.build(self.write("setups.json", setups_json() if setups is None else setups),
                                    self.write("pe.json", PE), self.output, revision="0123abcd",
                                    evidence_path=self.write("evidence.json", evidence), selected=selected,
                                    car_usage=car_usage, **kwargs)
        return count, self.output.read_text(encoding="utf-8")

    def selected_without(self, name, header=None):
        """A copy of analysis/selected without `name`, or with its first line replaced by `header`."""
        directory = self.root / "selected"
        shutil.copytree(SELECTED, directory)
        if header is None:
            (directory / name).unlink()
        else:
            lines = (directory / name).read_text(encoding="utf-8").splitlines(keepends=True)
            (directory / name).write_text(header + "\n" + "".join(lines[1:]), encoding="utf-8")
        return directory


class PageTests(SetupDossierTestCase):
    def test_declarations_as_written_in_line_order_with_row_ids(self):
        count, page = self.build()
        self.assertEqual(count, 2)
        self.assertEqual(page.count('<section class="record" id="setup-'), 2)
        road = section(page, "ROAD")
        rows = re.findall(r'<tr id="setup-ROAD-line-(\d+)"><td>\1</td><td>(.*?)</td><td>(.*?)</td></tr>', road)
        self.assertEqual([(line, tag) for line, tag, _ in rows],
                         [("3", "<code>:BRAKE_DISTRIBUTION</code>"), ("4", "<code>:RELAXATION_LENGTH</code>"),
                          ("6", "<code>:GEARING_ARRAY</code>"), ("7", "(<code>:GEARING_ARRAY</code> row 1)"),
                          ("8", "(<code>:GEARING_ARRAY</code> row 2)"), ("9", "<code>:MASS</code>"),
                          ("10", "(untagged)")])
        shown = dict((line, values) for line, _, values in rows)
        self.assertEqual(shown["3"], '<span class="num">0.80</span>')
        self.assertEqual(shown["6"], '<span class="num">2</span> (2 rows follow)')
        self.assertEqual(shown["7"], '<span class="num">-1, -5.00</span>')
        self.assertEqual(shown["9"], '<span class="num">BALLAST, 100.00, 0.00, 0.4, 1.0</span>')
        # The untagged line is kept verbatim and not applied.
        self.assertIn("<code>/ F150 1998</code> kept verbatim, not applied", shown["10"])
        self.assertIn('<span class="label">unresolved</span>', shown["10"])
        track = section(page, "TRACK")
        self.assertIn('<tr id="setup-TRACK-line-14"><td>14</td><td>(<code>:GEARING_ARRAY</code> row 1)</td><td>'
                      '<span class="num">0, 2.700</span></td></tr>', track)
        self.assertIn('(1 row follows)', track)
        self.assertIn("Declared at line 2 of <code>DATA/ASCII/CARS/CARSETUP.DAT</code>.", road)
        summary = page[page.index('<h2 id="summary">Summary</h2>'):page.index('<section class="record"')]
        self.assertEqual(re.findall(r'<tr><td><a href="#setup-(\w+)">\1</a></td><td>(\d+)</td></tr>', summary),
                         [("ROAD", "2"), ("TRACK", "11")])
        self.assertIn("no units, physics, gear, angle or menu meaning", setup_dossier.__doc__)
        self.assertIn("The meaning, units and physics of the values are not established", page)

    def test_store_tables_have_one_row_per_tag_linked_to_their_sites(self):
        _, page = self.build()
        stored = setup_dossier.setup_tags()
        self.assertEqual(set(stored), set(SETUP_FIELD_STORES))
        self.assertEqual(stored[:3], ["RELAXATION_LENGTH", "BRAKE_PAD_FRICTION", "BRAKE_DISTRIBUTION"])
        self.assertEqual(stored[-1], "WHEEL_TOE_IN")
        handlers = setup_dossier.handler_tags()
        self.assertEqual(handlers, ["GEARING_ARRAY", "AEROFOIL_ANGLES", "SUSPENSION_NATURAL_LENGTH", "MASS"])
        self.assertEqual(re.findall(r'<tr id="setup-store-(\w+)">', page), stored + handlers)
        relaxation = store_row(page, "RELAXATION_LENGTH")
        self.assertIn("<code>cmp eax, 0xd6</code> "
                      '<a href="routines.html#site-0052419c"><code>0x0052419c</code></a>, then <code>jg</code> '
                      '<a href="routines.html#site-005241df"><code>0x005241df</code></a>', relaxation)
        self.assertIn('<code>+ 0x18</code>: <a href="routines.html#site-005241e8">', relaxation)
        # A tag no compare names is selected between its neighbours' compares.
        between = store_row(page, "SUSPENSION_MIN_EXTENSION")
        self.assertIn("no compare names <code>0x109</code>", between)
        self.assertIn("<code>cmp eax, 0x10a</code> "
                      '<a href="routines.html#site-005241ed"><code>0x005241ed</code></a> not jumping', between)
        self.assertIn("<code>cmp eax, 0x108</code> "
                      '<a href="routines.html#site-00524333"><code>0x00524333</code></a> jumping', between)
        for tag, entry in SETUP_FIELD_STORES.items():
            row = store_row(page, tag)
            for store in entry["offsets"].values():
                for va in (store["read"], *store["sites"]):
                    self.assertIn(f'href="routines.html#site-{int(va, 16):08x}"', row, (tag, va))
        gearing = store_row(page, "GEARING_ARRAY")
        self.assertIn('<a href="routines.html#site-005243a9"><code>0x005243a9</code></a> to '
                      '<a href="routines.html#site-005243d3"><code>0x005243d3</code></a>', gearing)
        self.assertIn("<code>+ 0x1c + ecx*4</code> dword <code>gearing_array_slot_index_m1</code>", gearing)
        self.assertIn('integer reader: <a href="routines.html#site-005243ab">', gearing)
        mass = store_row(page, "MASS")
        self.assertIn('enum reader: <a href="routines.html#site-0052441e">', mass)
        self.assertLess(mass.index("+ 0x114"), mass.index("+ 0x128"))
        for tag, entry in SETUP_MAPPED_HANDLERS.items():
            row = store_row(page, tag)
            for site, write in entry["record_writes"].items():
                self.assertIn(f'href="routines.html#site-{int(site, 16):08x}"', row, (tag, site))
                self.assertIn(f'<code>{write["field"]}</code>', row)
        # The INHERIT_TYPE path and copy are linked, and the data says no setup inherits.
        stores = page[page.index('<h2 id="field-stores">'):page.index('<h2 id="summary">')]
        for va in setup_dossier.copy_site_vas():
            self.assertIn(f'href="routines.html#site-{int(va, 16):08x}"', stores)
        self.assertIn("<code>+ 0x44</code>, <code>+ 0x54</code>", stores)
        self.assertIn("No setup in <code>CARSETUP.DAT</code> declares <code>:INHERIT_TYPE</code>", stores)

    def test_loaded_by_links_the_routines_pages_file_sections(self):
        _, page = self.build()
        loaded = page[page.index("<dt>Loaded by</dt>"):page.index("</dl>")]
        for name, va in (("load_setup_database", "00524130"), ("copy_setup_record", "00524700"),
                         ("find_setup_record", "00524ae0")):
            self.assertIn(f'<a href="routines.html#asm-{name}"><code>{name}</code></a> (<code>0x{va}</code>)', loaded)
        self.assertIn("not annotated routines", loaded)

    def test_inheriting_setup_is_labelled_unresolved(self):
        _, page = self.build(setups_json(INHERITING))
        track = section(page, "TRACK")
        self.assertIn('<span class="label">unresolved</span>: <code>:INHERIT_TYPE</code> '
                      '<a href="#setup-ROAD">ROAD</a> on line 12', track)
        self.assertIn('<tr id="setup-TRACK-line-12"><td>12</td><td><code>:INHERIT_TYPE</code></td><td>parent '
                      '<a href="#setup-ROAD">ROAD</a>', track)
        self.assertIn('href="routines.html#asm-copy_setup_record"', track)
        self.assertIn("<th>Parent (unresolved)</th>", page)
        self.assertIn('<span class="label">unresolved</span>: 1 setup in <code>CARSETUP.DAT</code> declares '
                      '<code>:INHERIT_TYPE</code> (<a href="#setup-TRACK">TRACK</a>)', page)
        self.assertNotIn("No setup in", page)
        # Only TRACK's own declarations are shown: none of ROAD's values is copied in.
        self.assertNotIn("BALLAST", track)

    def test_used_by_cars_block_links_the_cars_page(self):
        _, page = self.build(car_usage=USAGE)
        road = section(page, "ROAD")
        block = road[road.index('<h3 id="setup-ROAD-used-by">'):road.index("<h3>Declarations")]
        self.assertEqual(re.findall(r'href="cars\.html#car-(\w+)">\1</a></td><td><a href="cars\.html#'
                                    r'car-store-CAR_SETUP_TYPE"><code>CAR_SETUP_TYPE</code></a></td><td>'
                                    r'<span class="label">([^<]*)</span>', block),
                         [("ROADSTER", BYTE_CHECKED.replace("'", "&#x27;")), ("COUPE", DECLARED)])
        self.assertIn("2 cars.", block)
        track = section(page, "TRACK")
        self.assertIn('<h3 id="setup-TRACK-used-by">Used by cars</h3><p>Not named by any car', track)
        self.assertIn("<code>CAR_SETUP_TYPE</code> names it", page)
        # Without the index, as from the command line, there is no block.
        _, standalone = self.build()
        self.assertNotIn("used-by", standalone)
        self.assertNotIn("cars.html#", standalone)

    def test_anchors_are_unique_and_every_internal_link_resolves(self):
        _, page = self.build(setups_json(INHERITING), car_usage=USAGE)
        parsed = Links(page)
        self.assertEqual([name for name, count in Counter(parsed.ids).items() if count > 1], [])
        internal = [href[1:] for href in parsed.hrefs if href.startswith("#")]
        self.assertTrue(internal)
        self.assertEqual([href for href in internal if href not in parsed.ids], [])
        # Besides the nav bar and the notice, the page links only routines.html and cars.html fragments.
        nav = {page for page, _ in PAGES if page not in (INDEX_PAGE, setup_dossier.PAGE)}
        self.assertEqual({href for href in parsed.hrefs if not href.startswith("#") and "#" not in href},
                         nav | set(NOTICE_LINKS))
        self.assertEqual({href.split("#")[0] for href in parsed.hrefs if "#" in href and not href.startswith("#")},
                         {"routines.html", "cars.html"})
        # Every byte-checked site the page links is in field-evidence.json, which the routines page anchors.
        sites = {int(href.removeprefix("routines.html#site-"), 16) for href in parsed.hrefs
                 if href.startswith("routines.html#site-")}
        self.assertEqual(sites, setup_dossier.site_vas())
        self.assertLessEqual(sites, {site["va"] for site in EVIDENCE})

    def test_notice_revision_nav_and_no_scripts(self):
        _, page = self.build(entrance=True)
        self.assertEqual(page.count(rights_notice()), 1)
        self.assertLess(page.index(rights_notice()), page.index("<h1>"))
        self.assertIn("<dt>Producer revision</dt><dd><code>0123abcd</code> (<code>scripts/setup_dossier.py</code>)</dd>",
                      page)
        self.assertIn('<a href="bodies.html">Bodies</a> | <strong>Setups</strong> | <a href="pcg.html">', page)
        self.assertIn('<a href="index.html">Explore findings</a>', page)
        self.assertEqual(Links(page).scripts, 0)
        self.assertNotRegex(page.replace(rights_notice(), ""), r"https?://")
        self.assertNotIn("<script", page)


class RefusalTests(SetupDossierTestCase):
    def refuse(self, pattern, **kwargs):
        with self.assertRaisesRegex(ValueError, pattern):
            self.build(**kwargs)
        self.assertFalse(self.output.exists())

    def test_duplicate_setup_names(self):
        setups = setups_json()
        setups["records"].append(copy.deepcopy(setups["records"][0]))
        self.refuse("setups.json has duplicate record name 'ROAD'", setups=setups)

    def test_inherit_type_that_names_no_earlier_setup(self):
        setups = setups_json(INHERITING)
        setups["records"].reverse()
        self.refuse("'TRACK' inherits 'ROAD', which is not an earlier record", setups=setups)

    def test_malformed_records(self):
        setups = setups_json()
        del setups["records"][1]["line"]
        self.refuse(r"setups.json.records\[1\] has no 'line'", setups=setups)
        self.refuse("setups.json has no records", setups={**setups_json(), "records": []})
        setups = setups_json()
        setups["records"][0]["fields"]["BRAKE_DISTRIBUTION"]["written"] = ["0.81"]
        self.refuse(r"written '0.81' does not parse to the values setups.json holds \[0.8\]", setups=setups)
        setups = setups_json()
        del setups["records"][0]["fields"]["MASS"]["written"]
        self.refuse(r"fields.MASS.written must be a list of strings", setups=setups)
        setups = setups_json()
        setups["records"][0]["fields"]["GEARING_ARRAY"]["rows"].pop()
        self.refuse(r"fields.GEARING_ARRAY has 1 rows, its count says 2", setups=setups)
        setups = setups_json()
        setups["records"][0]["fields"]["GEARING_ARRAY"]["rows"][0]["written"] = ["-1,", "-5.5"]
        self.refuse(r"rows\[0\]: written '-1, -5.5' is not the integer and number", setups=setups)
        setups = setups_json()
        setups["records"][0]["fields"]["WHEEL_CAMBER"] = {"line": 99, "values": [1.0], "written": ["1.0"]}
        self.refuse(r":WHEEL_CAMBER is not a tag the setup loader dispatches", setups=setups)
        setups = setups_json()
        setups["records"][0]["untagged"][0]["line"] = 3
        self.refuse(r"records\[0\] declares more than one thing on line 3", setups=setups)

    def test_linked_site_missing_from_field_evidence(self):
        evidence = [site for site in EVIDENCE if site["va"] != RELAXATION_STORE]
        self.refuse("These linked setup sites are not in field-evidence.json: 0x005241e8", evidence=evidence)
        copy_call = int(SETUP_COPY["call"], 16)
        self.refuse("0x005243fd", evidence=[site for site in EVIDENCE if site["va"] != copy_call])
        handler_end = setup_dossier.handler_span("MASS")[1]
        self.refuse(f"0x{handler_end:08x}", evidence=[site for site in EVIDENCE if site["va"] != handler_end])

    def test_missing_routine_file_section(self):
        self.refuse("The routines page has no section asm-find_setup_record: find_setup_record.asm, the setup lookup "
                    "routine", selected=self.selected_without("find_setup_record.asm"))

    def test_routine_file_that_starts_elsewhere(self):
        selected = self.selected_without("copy_setup_record.asm",
                                         "; Analyst label: copy_setup_record; export span 0x00524704..0x00524adc")
        self.refuse("copy_setup_record.asm, the setup copy routine this page links to, starts at 0x00524704, not "
                    "0x00524700", selected=selected)

    def test_usage_naming_an_unknown_setup(self):
        usage = copy.deepcopy(USAGE)
        usage["setups"]["GONE"] = [("ROADSTER", "CAR_SETUP_TYPE", BYTE_CHECKED)]
        self.refuse("The cars name setups records that are not in the database: GONE", car_usage=usage)
        self.refuse("The cars' reverse index has no setups entry", car_usage={"engines": {}})

    def test_pe_without_sha256(self):
        with self.assertRaisesRegex(ValueError, "PE metadata has no sha256"):
            setup_dossier.build(self.write("setups.json", setups_json()), self.write("pe.json", {}), self.output,
                                evidence_path=self.write("evidence.json", EVIDENCE))
        self.assertFalse(self.output.exists())

    def test_source_hash_and_file_checks(self):
        self.refuse("CARSETUP.DAT not found under", game_dir=self.root / "empty-game")
        self.refuse("does not match setups.json's SHA-256",
                    game_dir=self.write_game(SETUPS.replace("2.700", "2.75")))
        # A setups.json whose hash matches but whose tokens are not the file's is refused line by line.
        setups = setups_json()
        setups["records"][1]["fields"]["GEARING_ARRAY"]["rows"][0]["written"] = ["0,", "2.70"]
        setups["records"][1]["fields"]["GEARING_ARRAY"]["rows"][0]["values"] = [0, 2.7]
        self.refuse(r"setup 'TRACK': line 14 of DATA/ASCII/CARS/CARSETUP.DAT is not '0, 2.70'", setups=setups,
                    game_dir=self.write_game())
        _, page = self.build(game_dir=self.write_game())
        self.assertIn('<span class="num">0, 2.700</span>', page)

    def test_coinciding_ids(self):
        # A setup named like a fixed id cannot exist (record names hold no "-"), so force the clash through render.
        setups = setups_json()
        original = setup_dossier.render

        def clashing(*args, **kwargs):
            return original(*args, **kwargs).replace('id="setup-TRACK"', 'id="setup-ROAD"')
        setup_dossier.render = clashing
        self.addCleanup(setattr, setup_dossier, "render", original)
        self.refuse("These page anchors are not unique: setup-ROAD", setups=setups)


class CommandTests(SetupDossierTestCase):
    def test_writes_the_page_and_fails_loudly(self):
        setups = self.write("setups.json", setups_json())
        game_dir = self.write_game()
        result = subprocess.run([sys.executable, str(SCRIPT), "--setups", str(setups), "--game", str(game_dir),
                                 "--output", str(self.output)], capture_output=True, text=True, check=False)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"Wrote 2 setups to {self.output}", result.stdout)
        page = self.output.read_text(encoding="utf-8")
        self.assertIn('id="setup-store-MASS"', page)
        self.assertIn('<span class="num">0.80</span>', page)
        result = subprocess.run([sys.executable, str(SCRIPT), "--setups", str(self.root / "missing.json"),
                                 "--game", str(game_dir), "--output", str(self.root / "other.html")],
                                capture_output=True, text=True, check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("setup_dossier.py: Setup database (run scripts/text_database.py first) not found", result.stderr)
        self.assertFalse((self.root / "other.html").exists())


if __name__ == "__main__":
    unittest.main()
