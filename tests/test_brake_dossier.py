"""Synthetic "Brakes" page tests; these use no game data."""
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
import brake_dossier
from dossier_common import INDEX_PAGE, NOTICE_LINKS, PAGES, rights_notice
from text_database import BRAKE_FIELD_STORES, BYTE_CHECKED, DECLARED, REPO_ROOT, load_known_tags, parse_brakes

SCRIPT = REPO_ROOT / "scripts/brake_dossier.py"
KNOWN_TAGS = load_known_tags(REPO_ROOT / "analysis/tags.json")
PE = json.loads((REPO_ROOT / "analysis/pe-metadata.json").read_text())
EVIDENCE = json.loads((REPO_ROOT / "analysis/selected/field-evidence.json").read_text())
SELECTED = REPO_ROOT / "analysis/selected"
# ROAD declares its tags out of payload order, with a comment line between; TRACK keeps 0.20 as declared.
BRAKES = """// Brakes for the brake page
:TYPE ROAD
:BRAKE_MAX_FORCE 400.00 6000.00
:BRAKE_SPEED 5.0

:BRAKE_RADIUS 0.24 0.24
:ADDITIONAL_BRAKING 11000.0
:TYPE TRACK
:BRAKE_SPEED 0.20
:BRAKE_RADIUS 0.22 0.22
:BRAKE_MAX_FORCE 500.00 6000.00
:ADDITIONAL_BRAKING 0.0
:END
"""
# TRACK inherits from ROAD, which no demo brake does.
INHERITING = BRAKES.replace(":TYPE TRACK\n", ":TYPE TRACK\n:INHERIT_TYPE ROAD\n")
# The cars' reverse index as text_database.car_usage() gives it: two cars name ROAD, none names TRACK.
USAGE = {"engines": {}, "gearboxes": {}, "tyres": {}, "brakes": {
    "ROAD": [("ROADSTER", "CAR_BRAKE_TYPE", BYTE_CHECKED), ("COUPE", "CAR_BRAKE_TYPE", DECLARED)]}}
BRAKE_SPEED_STORE = 0x0052091E


def brakes_json(text=BRAKES):
    return {"source": "DATA/ASCII/CARS/BRAKDATA.DAT", "sha256": hashlib.sha256(text.encode()).hexdigest(),
            "records": parse_brakes(text, KNOWN_TAGS), "effective_fields": {}}


def section(page, name):
    start = page.index(f'<section class="record" id="brake-{name}">')
    return page[start:page.index("</section>", start)]


def store_row(page, tag):
    start = page.index(f'<tr id="brake-store-{tag}">')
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


class BrakeDossierTestCase(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.output = self.root / "research" / brake_dossier.PAGE

    def write(self, name, data):
        path = self.root / name
        path.write_text(json.dumps(data), encoding="utf-8")
        return path

    def write_game(self, text=BRAKES):
        game_dir = self.root / "game"
        source = game_dir / "DATA/ASCII/CARS/BRAKDATA.DAT"
        source.parent.mkdir(parents=True, exist_ok=True)
        source.write_text(text, encoding="utf-8")
        return game_dir

    def build(self, brakes=None, evidence=EVIDENCE, selected=SELECTED, car_usage=None, **kwargs):
        count = brake_dossier.build(self.write("brakes.json", brakes_json() if brakes is None else brakes),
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


class PageTests(BrakeDossierTestCase):
    def test_declarations_as_written_in_line_order_with_row_ids(self):
        count, page = self.build()
        self.assertEqual(count, 2)
        self.assertEqual(page.count('<section class="record" id="brake-'), 2)
        rows = re.findall(r'<tr id="brake-ROAD-line-(\d+)"><td>\d+</td><td><code>:([A-Z_]+)</code></td><td>'
                          r'<span class="num">([^<]*)</span></td></tr>', section(page, "ROAD"))
        self.assertEqual(rows, [("3", "BRAKE_MAX_FORCE", "400.0 6000.0"), ("4", "BRAKE_SPEED", "5.0"),
                                ("6", "BRAKE_RADIUS", "0.24 0.24"), ("7", "ADDITIONAL_BRAKING", "11000.0")])
        self.assertIn('<tr id="brake-TRACK-line-9"><td>9</td><td><code>:BRAKE_SPEED</code></td><td>'
                      '<span class="num">0.2</span></td></tr>', section(page, "TRACK"))
        self.assertIn("Declared at line 2 of <code>DATA/ASCII/CARS/BRAKDATA.DAT</code>.", section(page, "ROAD"))
        summary = page[page.index("<h2>Summary</h2>"):page.index('<section class="record"')]
        self.assertEqual(re.findall(r'<tr><td><a href="#brake-(\w+)">\1</a></td><td>(\d+)</td></tr>', summary),
                         [("ROAD", "2"), ("TRACK", "8")])
        self.assertIn("no units, physics or menu meaning", brake_dossier.__doc__)
        self.assertIn("The meaning, units and physics of the values are not established", page)

    def test_exact_source_tokens_survive_when_game_dir_is_verified(self):
        source = BRAKES.replace(":BRAKE_RADIUS 0.22 0.22", ":BRAKE_RADIUS 0.3000 0.3000").replace(
            ":ADDITIONAL_BRAKING 0.0", ":ADDITIONAL_BRAKING 0000.0")
        _, page = self.build(brakes_json(source), game_dir=self.write_game(source))
        self.assertIn('<tr id="brake-ROAD-line-3"><td>3</td><td><code>:BRAKE_MAX_FORCE</code></td><td>'
                      '<span class="num">400.00 6000.00</span></td></tr>', section(page, "ROAD"))
        track = section(page, "TRACK")
        self.assertIn('<tr id="brake-TRACK-line-9"><td>9</td><td><code>:BRAKE_SPEED</code></td><td>'
                      '<span class="num">0.20</span></td></tr>', track)
        self.assertIn('<tr id="brake-TRACK-line-10"><td>10</td><td><code>:BRAKE_RADIUS</code></td><td>'
                      '<span class="num">0.3000 0.3000</span></td></tr>', track)
        self.assertIn('<tr id="brake-TRACK-line-12"><td>12</td><td><code>:ADDITIONAL_BRAKING</code></td><td>'
                      '<span class="num">0000.0</span></td></tr>', track)

    def test_store_table_has_one_row_per_tag_in_payload_order_linked_to_its_sites(self):
        _, page = self.build()
        self.assertEqual(re.findall(r'<tr id="brake-store-(\w+)">', page),
                         ["BRAKE_SPEED", "BRAKE_RADIUS", "BRAKE_MAX_FORCE", "ADDITIONAL_BRAKING"])
        self.assertEqual(brake_dossier.brake_tags(), ["BRAKE_SPEED", "BRAKE_RADIUS", "BRAKE_MAX_FORCE",
                                                      "ADDITIONAL_BRAKING"])
        speed = store_row(page, "BRAKE_SPEED")
        self.assertIn("<code>cmp eax, 0x1a</code> "
                      '<a href="routines.html#site-005208ee"><code>0x005208ee</code></a>, then <code>jg</code> '
                      '<a href="routines.html#site-00520915"><code>0x00520915</code></a>', speed)
        self.assertIn('<code>+ 0x14</code>: <a href="routines.html#site-00520919">', speed)
        self.assertIn('<code>+ 0x14</code>: <a href="routines.html#site-0052091e">', speed)
        radius = store_row(page, "BRAKE_RADIUS")
        self.assertIn("<code>+ 0x1c</code><br><code>+ 0x20</code>", radius)
        self.assertIn("<code>brake_radius_first</code><br><code>brake_radius_second</code>", radius)
        self.assertNotIn("<code>jg</code>", radius)
        for tag, entry in BRAKE_FIELD_STORES.items():
            row = store_row(page, tag)
            for store in entry["offsets"].values():
                for va in (store["read"], *store["sites"]):
                    self.assertIn(f'href="routines.html#site-{int(va, 16):08x}"', row, (tag, va))
        # The INHERIT_TYPE path and copy are linked, and the data says no brake inherits.
        stores = page[page.index('<h2 id="field-stores">'):page.index("<table>", page.index('<h2 id="field-stores">'))]
        for va in ("00520926", "00520937", "0052093f", "00520948"):
            self.assertIn(f'href="routines.html#site-{va}"', stores)
        self.assertIn("<code>+ 0x18</code>, <code>+ 0x24</code>, which no tag stores", stores)
        self.assertIn("No brake in <code>BRAKDATA.DAT</code> declares <code>:INHERIT_TYPE</code>", stores)

    def test_loaded_by_links_the_routines_pages_file_sections(self):
        _, page = self.build()
        loaded = page[page.index("<dt>Loaded by</dt>"):page.index("</dl>")]
        for name, va in (("load_brake_database", "00520820"), ("copy_brake_record", "005209d0"),
                         ("find_brake_record", "00520a20")):
            self.assertIn(f'<a href="routines.html#asm-{name}"><code>{name}</code></a> (<code>0x{va}</code>)', loaded)
        self.assertIn("not annotated routines", loaded)

    def test_inheriting_brake_is_labelled_unresolved(self):
        _, page = self.build(brakes_json(INHERITING))
        track = section(page, "TRACK")
        self.assertIn('<span class="label">unresolved</span>: <code>:INHERIT_TYPE</code> '
                      '<a href="#brake-ROAD">ROAD</a> on line 9', track)
        self.assertIn('href="routines.html#asm-copy_brake_record"', track)
        self.assertIn("<th>Parent (unresolved)</th>", page)
        self.assertIn('<span class="label">unresolved</span>: 1 brake in <code>BRAKDATA.DAT</code> declares '
                      '<code>:INHERIT_TYPE</code> (<a href="#brake-TRACK">TRACK</a>)', page)
        self.assertNotIn("No brake in", page)
        # Only TRACK's own declarations are shown: none of ROAD's values is copied in.
        self.assertNotIn("11000.0", track)

    def test_used_by_cars_block_links_the_cars_page(self):
        _, page = self.build(car_usage=USAGE)
        road = section(page, "ROAD")
        block = road[road.index('<h3 id="brake-ROAD-used-by">'):road.index("<h3>Declarations")]
        self.assertEqual(re.findall(r'href="cars\.html#car-(\w+)">\1</a></td><td><a href="cars\.html#'
                                    r'car-store-CAR_BRAKE_TYPE"><code>CAR_BRAKE_TYPE</code></a></td><td>'
                                    r'<span class="label">([^<]*)</span>', block),
                         [("ROADSTER", BYTE_CHECKED.replace("'", "&#x27;")), ("COUPE", DECLARED)])
        self.assertIn("2 cars.", block)
        track = section(page, "TRACK")
        self.assertIn('<h3 id="brake-TRACK-used-by">Used by cars</h3><p>Not named by any car', track)
        self.assertIn("<code>CAR_BRAKE_TYPE</code> names it", page)
        # Without the index, as from the command line, there is no block.
        _, standalone = self.build()
        self.assertNotIn("used-by", standalone)
        self.assertNotIn("cars.html#", standalone)

    def test_anchors_are_unique_and_every_internal_link_resolves(self):
        _, page = self.build(brakes_json(INHERITING), car_usage=USAGE)
        parsed = Links(page)
        self.assertEqual([name for name, count in Counter(parsed.ids).items() if count > 1], [])
        internal = [href[1:] for href in parsed.hrefs if href.startswith("#")]
        self.assertTrue(internal)
        self.assertEqual([href for href in internal if href not in parsed.ids], [])
        # Besides the nav bar and the notice, the page links only routines.html and cars.html fragments.
        nav = {page for page, _ in PAGES if page not in (INDEX_PAGE, brake_dossier.PAGE)}
        self.assertEqual({href for href in parsed.hrefs if not href.startswith("#") and "#" not in href},
                         nav | set(NOTICE_LINKS))
        self.assertEqual({href.split("#")[0] for href in parsed.hrefs if "#" in href and not href.startswith("#")},
                         {"routines.html", "cars.html"})

    def test_notice_revision_nav_and_no_scripts(self):
        _, page = self.build(entrance=True)
        self.assertEqual(page.count(rights_notice()), 1)
        self.assertLess(page.index(rights_notice()), page.index("<h1>"))
        self.assertIn("<dt>Producer revision</dt><dd><code>0123abcd</code> (<code>scripts/brake_dossier.py</code>)</dd>",
                      page)
        self.assertIn('<a href="tyres.html">Tyres</a> | <strong>Brakes</strong> | <a href="bodies.html">Bodies</a> | <a href="setups.html">Setups</a> | <a href="pcg.html">', page)
        self.assertIn('<a href="index.html">Explore findings</a>', page)
        self.assertEqual(Links(page).scripts, 0)
        self.assertNotRegex(page.replace(rights_notice(), ""), r"https?://")


class RefusalTests(BrakeDossierTestCase):
    def refuse(self, pattern, **kwargs):
        with self.assertRaisesRegex(ValueError, pattern):
            self.build(**kwargs)
        self.assertFalse(self.output.exists())

    def test_duplicate_brake_names(self):
        brakes = brakes_json()
        brakes["records"].append(copy.deepcopy(brakes["records"][0]))
        self.refuse("brakes.json has duplicate record name 'ROAD'", brakes=brakes)

    def test_inherit_type_that_names_no_earlier_brake(self):
        brakes = brakes_json(INHERITING)
        brakes["records"].reverse()
        self.refuse("'TRACK' inherits 'ROAD', which is not an earlier record", brakes=brakes)

    def test_malformed_records(self):
        brakes = brakes_json()
        del brakes["records"][1]["line"]
        self.refuse(r"brakes.json.records\[1\] has no 'line'", brakes=brakes)
        self.refuse("brakes.json has no records", brakes={**brakes_json(), "records": []})

    def test_linked_site_missing_from_field_evidence(self):
        evidence = [site for site in EVIDENCE if site["va"] != BRAKE_SPEED_STORE]
        self.refuse("These linked brake sites are not in field-evidence.json: 0x0052091e", evidence=evidence)
        copy_call = int(brake_dossier.BRAKE_COPY["call"], 16)
        self.refuse("0x00520948", evidence=[site for site in EVIDENCE if site["va"] != copy_call])

    def test_missing_routine_file_section(self):
        self.refuse("The routines page has no section asm-find_brake_record: find_brake_record.asm, the brake lookup "
                    "routine", selected=self.selected_without("find_brake_record.asm"))

    def test_routine_file_that_starts_elsewhere(self):
        selected = self.selected_without("copy_brake_record.asm",
                                         "; Analyst label: copy_brake_record; export span 0x005209d4..0x00520a1d")
        self.refuse("copy_brake_record.asm, the brake copy routine this page links to, starts at 0x005209d4, not "
                    "0x005209d0", selected=selected)

    def test_usage_naming_an_unknown_brake(self):
        usage = copy.deepcopy(USAGE)
        usage["brakes"]["GONE"] = [("ROADSTER", "CAR_BRAKE_TYPE", BYTE_CHECKED)]
        self.refuse("The cars name brakes records that are not in the database: GONE", car_usage=usage)
        self.refuse("The cars' reverse index has no brakes entry", car_usage={"engines": {}})

    def test_pe_without_sha256(self):
        with self.assertRaisesRegex(ValueError, "PE metadata has no sha256"):
            brake_dossier.build(self.write("brakes.json", brakes_json()), self.write("pe.json", {}), self.output,
                                evidence_path=self.write("evidence.json", EVIDENCE))
        self.assertFalse(self.output.exists())

    def test_source_hash_and_file_checks(self):
        self.refuse("BRAKDATA.DAT not found under", game_dir=self.root / "empty-game")
        self.refuse("does not match brakes.json's SHA-256",
                    game_dir=self.write_game(BRAKES.replace("0.20", "0.25")))
        brakes = brakes_json()
        brakes["records"][1]["fields"]["BRAKE_SPEED"]["values"] = [0.25]
        self.refuse(r"declares '0.20', but brakes.json holds 0.25", brakes=brakes, game_dir=self.write_game())


class CommandTests(BrakeDossierTestCase):
    def test_writes_the_page_and_fails_loudly(self):
        brakes = self.write("brakes.json", brakes_json())
        game_dir = self.write_game()
        result = subprocess.run([sys.executable, str(SCRIPT), "--brakes", str(brakes), "--game", str(game_dir),
                                 "--output", str(self.output)], capture_output=True, text=True, check=False)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"Wrote 2 brakes to {self.output}", result.stdout)
        page = self.output.read_text(encoding="utf-8")
        self.assertIn('id="brake-store-ADDITIONAL_BRAKING"', page)
        self.assertIn('<span class="num">0.20</span>', page)
        self.assertIn('<span class="num">400.00 6000.00</span>', page)
        result = subprocess.run([sys.executable, str(SCRIPT), "--brakes", str(self.root / "missing.json"),
                                 "--game", str(game_dir), "--output", str(self.root / "other.html")],
                                capture_output=True, text=True, check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("brake_dossier.py: Brake database (run scripts/text_database.py first) not found", result.stderr)
        self.assertFalse((self.root / "other.html").exists())


if __name__ == "__main__":
    unittest.main()
