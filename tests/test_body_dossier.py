"""Synthetic "Bodies" page tests; these use no game data."""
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
import body_dossier
from dossier_common import INDEX_PAGE, NOTICE_LINKS, PAGES, rights_notice
from text_database import (BODY_FIELD_STORES, BYTE_CHECKED, DECLARED, REPO_ROOT, effective_body_fields,
                           float32_bits, load_known_tags, parse_bodies, resolve_body_lists)

SCRIPT = REPO_ROOT / "scripts/body_dossier.py"
KNOWN_TAGS = load_known_tags(REPO_ROOT / "analysis/tags.json")
PE = json.loads((REPO_ROOT / "analysis/pe-metadata.json").read_text())
EVIDENCE = json.loads((REPO_ROOT / "analysis/selected/field-evidence.json").read_text())
SELECTED = REPO_ROOT / "analysis/selected"
# ROOT declares DIMENSIONS as zeros after its two COLLISION_SPHERE lines, so derive_body_dimensions recomputes it from
# them; its three MASS lines are one run, written with trailing zeros. CHILD declares OBJECT_3D_SHAPE and DIMENSIONS
# before its INHERIT_TYPE line, so the copy keeps the first and overwrites the second with ROOT's recomputed values;
# it declares MODEL_DOWNFORCE_FACTOR after it, its own, and inherits ROOT's AEROFOIL block. LONE declares one tag.
BODIES = """// Bodies for the body page
:TYPE ROOT
:GENERIC_BODY_FLAG 1
:OPEN_TOP 0
:MASS BODYWORK 20.00 0.5 0.5 0.5
:MASS BODYWORK 20.00 -0.5 0.5 0.5
:MASS ENGINE 100.0 0.0 0.2 1.0

:COLLISION_SPHERE 0.0 0.5 1.0 0.5
:COLLISION_SPHERE 0.0 0.5 -1.0 0.25
:DIMENSIONS 0.0 0.0 0.0
:OBJECT_3D_SHAPE ROOTSHAPE
:BUMPER_HEIGHT 0.42, 0.42
:MODEL_CD_FACTOR 5.0
:AEROFOIL
        :TYPE REAR_SPOILER
        :POSITION -0.9 1.03 -1.3
        :POSITION 0.9 1.03 -1.3
        :POSITION 0.9 1.17 -2.25
        :POSITION -0.9 1.17 -2.25
:TYPE CHILD
:OBJECT_3D_SHAPE CHILDSHAPE
:DIMENSIONS 1.0 2.0 3.0
:INHERIT_TYPE ROOT
:MODEL_DOWNFORCE_FACTOR 2.00
:MASS DRIVER 75.0 0.4 0.6 0.0
:TYPE LONE
:OPEN_TOP 1
:END
"""
# The cars' reverse index as text_database.car_usage() gives it: two cars name CHILD, none names ROOT or LONE.
USAGE = {"engines": {}, "gearboxes": {}, "tyres": {}, "brakes": {}, "bodies": {
    "CHILD": [("COUPE", "CAR_BODY_TYPE", BYTE_CHECKED), ("RALLY_CAR", "CAR_BODY_TYPE", DECLARED)]}}
DIMENSIONS_CALL = 0x0051FF54


def bodies_json(text=BODIES):
    records = parse_bodies(text.encode("ascii"), KNOWN_TAGS)
    return json.loads(json.dumps({
        "source": "DATA/ASCII/CARS/BODYDATA.DAT", "sha256": hashlib.sha256(text.encode()).hexdigest(),
        "records": records, "effective_fields": effective_body_fields(records), "lists": resolve_body_lists(records)}))


def section(page, name):
    start = page.index(f'<section class="record" id="body-{name}">')
    return page[start:page.index("</section>", start)]


def row(page, row_id):
    start = page.index(f'<tr id="{row_id}">')
    return page[start:page.index("</tr>", start)]


def elements(page, name, tag):
    """Body `name`'s element table for `tag`, from its heading to the next heading or the end of the section."""
    table = section(page, name)
    table = table[table.index(f'<h4 id="body-{name}-list-{tag}">'):]
    end = re.search(r"<h[34][ >]", table[4:])
    return table[:end.start() + 4] if end else table


def element_rows(table):
    """The table's data rows, each as its list of cell contents."""
    return [re.findall(r"<td>(.*?)</td>", item) for item in re.findall(r"<tr><td>(?:.*?)</tr>", table)]


def effective_row(page, name, tag):
    table = section(page, name)
    table = table[table.index(f'id="body-{name}-effective"'):]
    start = table.index(f'<tr><td><a href="#body-store-{tag}">')
    return table[start:table.index("</tr>", start)]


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


class BodyDossierTestCase(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.output = self.root / "research" / body_dossier.PAGE

    def write(self, name, data):
        path = self.root / name
        path.write_text(json.dumps(data), encoding="utf-8")
        return path

    def write_game(self, text=BODIES):
        game_dir = self.root / "game"
        source = game_dir / "DATA/ASCII/CARS/BODYDATA.DAT"
        source.parent.mkdir(parents=True, exist_ok=True)
        source.write_bytes(text.replace("\n", "\r\n").encode("ascii"))
        return game_dir

    def build(self, bodies=None, evidence=EVIDENCE, selected=SELECTED, car_usage=None, **kwargs):
        count = body_dossier.build(self.write("bodies.json", bodies_json() if bodies is None else bodies),
                                   self.write("pe.json", PE), self.output, revision="0123abcd",
                                   evidence_path=self.write("evidence.json", evidence), selected=selected,
                                   car_usage=car_usage, **kwargs)
        return count, self.output.read_text(encoding="utf-8")

    def build_written(self, **kwargs):
        """Build from BODIES with its BODYDATA.DAT (CRLF, as the demo's), so written tokens are shown."""
        text = BODIES
        bodies = bodies_json(text)
        bodies["sha256"] = hashlib.sha256(text.replace("\n", "\r\n").encode()).hexdigest()
        return self.build(bodies, game_dir=self.write_game(text), **kwargs)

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


class PageTests(BodyDossierTestCase):
    def test_declarations_as_written_in_line_order_with_row_ids(self):
        count, page = self.build_written()
        self.assertEqual(count, 3)
        self.assertEqual(page.count('<section class="record" id="body-'), 3)
        root = section(page, "ROOT")
        rows = re.findall(r'<tr id="body-ROOT-line-(\d+)"><td>\d+</td><td><code>:([A-Z_0-9]+)</code></td><td>'
                          r'<span class="num">([^<]*)</span>', root)
        self.assertEqual(rows, [("3", "GENERIC_BODY_FLAG", "1"), ("4", "OPEN_TOP", "0"),
                                ("5", "MASS", "BODYWORK 20.00 0.5 0.5 0.5"),
                                ("6", "MASS", "BODYWORK 20.00 -0.5 0.5 0.5"),
                                ("7", "MASS", "ENGINE 100.0 0.0 0.2 1.0"),
                                ("9", "COLLISION_SPHERE", "0.0 0.5 1.0 0.5"),
                                ("10", "COLLISION_SPHERE", "0.0 0.5 -1.0 0.25"),
                                ("11", "DIMENSIONS", "0.0 0.0 0.0"), ("12", "OBJECT_3D_SHAPE", "ROOTSHAPE"),
                                ("13", "BUMPER_HEIGHT", "0.42, 0.42"), ("14", "MODEL_CD_FACTOR", "5.0"),
                                ("16", "TYPE", "REAR_SPOILER"), ("17", "POSITION", "-0.9 1.03 -1.3"),
                                ("18", "POSITION", "0.9 1.03 -1.3"), ("19", "POSITION", "0.9 1.17 -2.25"),
                                ("20", "POSITION", "-0.9 1.17 -2.25")])
        self.assertIn('<tr id="body-ROOT-line-15"><td>15</td><td><code>:AEROFOIL</code></td><td>opens a block, to '
                      "line 20</td></tr>", root)
        # Each run of MASS or COLLISION_SPHERE lines is collapsed; CHILD's single MASS line is not.
        self.assertIn("<details><summary>3 <code>:MASS</code> lines, 5 to 7</summary>", root)
        self.assertIn("<details><summary>2 <code>:COLLISION_SPHERE</code> lines, 9 to 10</summary>", root)
        self.assertNotIn("<details>", section(page, "CHILD"))
        self.assertIn('<tr id="body-CHILD-line-26"><td>26</td><td><code>:MASS</code></td><td>'
                      '<span class="num">DRIVER 75.0 0.4 0.6 0.0</span>', section(page, "CHILD"))
        self.assertIn("Declared at line 2 of <code>DATA/ASCII/CARS/BODYDATA.DAT</code>.", root)
        summary = page[page.index('<h2 id="summary">'):page.index('<section class="record"')]
        self.assertEqual(re.findall(r'<tr><td><a href="#body-(\w+)">\1</a></td><td>(\d+)</td><td>(?:<a href="#body-(\w+)">'
                                    r'\w+</a>)?</td><td>(\d+)</td><td>(\d+)</td><td>(\d+)</td></tr>', summary),
                         [("ROOT", "2", "", "3", "2", "1"), ("CHILD", "21", "ROOT", "1", "0", "0"),
                          ("LONE", "27", "", "0", "0", "0")])
        self.assertIn("no units, physics or menu meaning", body_dossier.__doc__)
        self.assertIn("The meaning, units and physics of the values are not established", page)

    def test_parsed_values_are_shown_without_the_source_file(self):
        _, page = self.build()
        self.assertIn('<span class="num">BODYWORK 20.0 0.5 0.5 0.5</span>', section(page, "ROOT"))
        self.assertIn('<span class="num">0.42 0.42</span>', section(page, "ROOT"))

    def test_zero_dimensions_show_the_recomputed_values_and_their_lines(self):
        _, page = self.build_written()
        field = bodies_json()["records"][0]["fields"]["DIMENSIONS"]
        self.assertEqual(field["derived_from"], [9, 10])
        dimensions = row(page, "body-ROOT-line-11")
        self.assertIn('<span class="label">recomputed by <code>derive_body_dimensions</code></span> '
                      '(<a href="routines.html#asm-derive_body_dimensions"><code>derive_body_dimensions</code></a> '
                      "(<code>0x005206f0</code>))", dimensions)
        for value, bits in zip(field["derived"], field["derived_bits"], strict=True):
            self.assertIn(f'<span class="num">{value}</span> (<code>{bits}</code>)', dimensions)
        self.assertIn('<code>COLLISION_SPHERE</code> lines <a href="#body-ROOT-line-9">9</a>, '
                      '<a href="#body-ROOT-line-10">10</a> above it', dimensions)
        # A DIMENSIONS with a non-zero value is shown as declared.
        self.assertNotIn("recomputed", row(page, "body-CHILD-line-23"))

    def test_store_table_has_one_row_per_tag_in_payload_order_linked_to_its_sites(self):
        _, page = self.build()
        self.assertEqual(re.findall(r'<tr id="body-store-(\w+)">', page),
                         ["GENERIC_BODY_FLAG", "OPEN_TOP", "BUMPER_HEIGHT", "MODEL_CD_FACTOR",
                          "MODEL_DOWNFORCE_FACTOR", "DIMENSIONS", "OBJECT_3D_SHAPE"])
        self.assertEqual(body_dossier.body_tags(), re.findall(r'<tr id="body-store-(\w+)">', page))
        flag = row(page, "body-store-GENERIC_BODY_FLAG")
        self.assertIn("<code>cmp eax, 0x90</code> "
                      '<a href="routines.html#site-0051f99d"><code>0x0051f99d</code></a>, then <code>jg</code> '
                      '<a href="routines.html#site-0051f9d7"><code>0x0051f9d7</code></a>', flag)
        self.assertIn("<td>byte</td>", flag)
        bumper = row(page, "body-store-BUMPER_HEIGHT")
        self.assertIn("<code>+ 0x30</code><br><code>+ 0x34</code>", bumper)
        self.assertIn("<code>bumper_height_first</code><br><code>bumper_height_second</code>", bumper)
        self.assertNotIn("<code>jg</code>", bumper)
        dimensions = row(page, "body-store-DIMENSIONS")
        self.assertIn("<code>+ 0x58</code>: constant <code>0</code>", dimensions)
        self.assertIn('spill <a href="routines.html#site-0051fef9">', dimensions)
        self.assertIn(f'<a href="routines.html#site-{DIMENSIONS_CALL:08x}">', dimensions)
        self.assertIn('href="routines.html#asm-derive_body_dimensions"', dimensions)
        shape = row(page, "body-store-OBJECT_3D_SHAPE")
        self.assertIn("name (0x14 bytes)", shape)
        self.assertIn('string copy from <a href="routines.html#site-0051fa83">', shape)
        for tag, entry in BODY_FIELD_STORES.items():
            tag_row = row(page, f"body-store-{tag}")
            for store in entry["offsets"].values():
                for va in body_dossier.store_vas(store):
                    self.assertIn(f'href="routines.html#site-{int(va, 16):08x}"', tag_row, (tag, va))

    def test_list_table_rows_give_dispatch_element_head_and_linking(self):
        _, page = self.build()
        self.assertEqual(re.findall(r'<tr id="body-list-(\w+)">', page), ["MASS", "COLLISION_SPHERE", "AEROFOIL"])
        mass = row(page, "body-list-MASS")
        self.assertIn('<code>cmp eax, 0xa8</code> <a href="routines.html#site-0051fab9"><code>0x0051fab9</code></a>, '
                      'then jump <a href="routines.html#site-0051fabe">', mass)
        self.assertIn("<code>0x1c</code> bytes, <code>Fr3BodyMassElement</code>", mass)
        self.assertIn("<td><code>+ 0x20</code></td>", mass)
        self.assertIn('<code>+ 0x44</code> (<code>mass_sum</code>): <a href="routines.html#site-0051fb59">', mass)
        self.assertIn("at the head", mass)
        self.assertIn("reverse file order", mass)
        sphere = row(page, "body-list-COLLISION_SPHERE")
        self.assertIn("at the tail", sphere)
        self.assertIn('<a href="routines.html#site-00520009">', sphere)
        self.assertIn("then <code>jg</code>", sphere)
        aerofoil = row(page, "body-list-AEROFOIL")
        self.assertIn("<code>0x7c</code> bytes, <code>Fr3BodyAerofoil</code>", aerofoil)
        self.assertIn("<td><code>+ 0x24</code></td>", aerofoil)
        for tag, entry in body_dossier.LISTS.items():
            for va in body_dossier.list_site_vas(entry):
                self.assertIn(f'href="routines.html#site-{int(va, 16):08x}"', row(page, f"body-list-{tag}"), (tag, va))

    def test_inheritance_paragraph_states_the_copy_from_the_data(self):
        _, page = self.build()
        inheritance = page[page.index('<h2 id="inheritance">'):page.index('<h2 id="summary">')]
        for va in ("0051f9ef", "0051f9f6", "0051fa0a", "0051fa15", "0051fa21", "0051fa29"):
            self.assertIn(f'href="routines.html#site-{va}"', inheritance)
        self.assertIn('href="routines.html#asm-copy_body_record"', inheritance)
        self.assertIn('href="routines.html#asm-find_body_record"', inheritance)
        self.assertIn("1 of the 3 bodies in <code>BODYDATA.DAT</code> declares <code>:INHERIT_TYPE</code>", inheritance)
        copied = inheritance[inheritance.index("with the parent's value for"):inheritance.index("which no tag stores")]
        self.assertEqual(re.findall(r'#body-store-(\w+)"', copied),
                         ["OPEN_TOP", "BUMPER_HEIGHT", "MODEL_CD_FACTOR", "MODEL_DOWNFORCE_FACTOR", "DIMENSIONS"])
        self.assertIn('<a href="#body-store-OBJECT_3D_SHAPE"><code>OBJECT_3D_SHAPE</code></a> only when the body\'s '
                      "own name is empty", inheritance.replace("&#x27;", "'"))
        self.assertIn('never writes <a href="#body-store-GENERIC_BODY_FLAG"><code>GENERIC_BODY_FLAG</code></a>',
                      inheritance)
        self.assertIn("0 of the copies here would", inheritance)
        _, lone = self.build(bodies_json(BODIES.replace(":INHERIT_TYPE ROOT\n", "")))
        self.assertIn("No body in <code>BODYDATA.DAT</code> declares <code>:INHERIT_TYPE</code>", lone)
        self.assertNotIn("-effective", lone)

    def test_effective_fields_trace_copied_kept_overwritten_and_recomputed_values(self):
        _, page = self.build_written()
        child = section(page, "CHILD")
        self.assertIn('inherits from <a href="#body-ROOT">ROOT</a> on <a href="#body-CHILD-line-24">line 24</a>', child)
        self.assertIn('parent <a href="#body-ROOT">ROOT</a>; the record copy runs here', child)
        self.assertEqual(page.count('-effective">Effective fields</h3>'), 1)
        self.assertIn("<td>copied</td><td>inherited</td>", effective_row(page, "CHILD", "OPEN_TOP"))
        self.assertIn('copied from <a href="#body-ROOT-line-4">ROOT line 4</a> along CHILD &rarr; ROOT',
                      effective_row(page, "CHILD", "OPEN_TOP"))
        own = effective_row(page, "CHILD", "MODEL_DOWNFORCE_FACTOR")
        self.assertIn('<span class="num">2.00</span>', own)
        self.assertIn('own <a href="#body-CHILD-line-25">line 25</a>', own)
        kept = effective_row(page, "CHILD", "OBJECT_3D_SHAPE")
        self.assertIn("<td>copied only when the body&#x27;s own is empty</td><td>declared</td>", kept)
        self.assertIn("CHILDSHAPE", kept)
        flag = effective_row(page, "CHILD", "GENERIC_BODY_FLAG")
        self.assertIn("<td>never copied</td><td>not declared (zero-filled)</td><td></td>", flag)
        self.assertIn("not declared along CHILD &rarr; ROOT: zero-filled", flag)
        dimensions = effective_row(page, "CHILD", "DIMENSIONS")
        derived = bodies_json()["records"][0]["fields"]["DIMENSIONS"]
        for value, bits in zip(derived["derived"], derived["derived_bits"], strict=True):
            self.assertIn(f'<span class="num">{value}</span> (<code>{bits}</code>)', dimensions)
        self.assertIn('recomputed by <code>derive_body_dimensions</code></span> (<a href="routines.html#asm-'
                      'derive_body_dimensions">', dimensions)
        self.assertIn('<code>COLLISION_SPHERE</code> lines <a href="#body-ROOT-line-9">9</a>, '
                      '<a href="#body-ROOT-line-10">10</a> of ROOT; declared <span class="num">0.0 0.0 0.0</span>',
                      dimensions)
        self.assertIn('copied from <a href="#body-ROOT-line-11">ROOT line 11</a>', dimensions)
        self.assertNotIn("1.0 2.0 3.0", dimensions)
        self.assertIn('Declarations the copy overwrote: <code>DIMENSIONS</code> on '
                      '<a href="#body-CHILD-line-23">line 23</a>.', child)
        self.assertIn('<code>OBJECT_3D_SHAPE</code> on <a href="#body-CHILD-line-22">line 22</a>.', child)
        self.assertNotIn("Possibly overwriting\" warning for", child)

    def test_lists_block_counts_own_lines_and_traces_the_copied_aerofoil_list(self):
        _, page = self.build()
        root, child = section(page, "ROOT"), section(page, "CHILD")
        self.assertIn('<tr><td><a href="#body-list-MASS"><code>MASS</code></a></td><td>3</td><td>3 elements, from the '
                      "body's own lines</td></tr>", root)
        self.assertIn('<tr><td><a href="#body-list-AEROFOIL"><code>AEROFOIL</code></a></td><td>1</td><td>1 element, '
                      "from the body's own blocks</td></tr>", root)
        self.assertIn('<tr><td><a href="#body-list-AEROFOIL"><code>AEROFOIL</code></a></td><td>0</td><td>1 element, '
                      'from the head: copied by <code>:INHERIT_TYPE</code> from the blocks at '
                      '<a href="#body-ROOT-line-15">ROOT line 15</a></td></tr>', child)
        self.assertIn('<tr><td><a href="#body-list-COLLISION_SPHERE"><code>COLLISION_SPHERE</code></a></td><td>0</td>'
                      "<td>0 elements, from the body's own lines</td></tr>", child)
        self.assertIn("<td>0</td><td>empty</td>", section(page, "LONE"))

    def test_mass_and_collision_sphere_elements_in_loader_order_linked_to_their_lines(self):
        _, page = self.build_written()
        lists = bodies_json()["lists"]
        mass = elements(page, "ROOT", "MASS")
        self.assertIn('<h4 id="body-ROOT-list-MASS"><a href="#body-list-MASS"><code>MASS</code></a> elements</h4>'
                      "<p>3 elements, from the list head (reverse file order).</p>", mass)
        self.assertIn("<details><summary>3 <code>MASS</code> elements, from the head</summary>", mass)
        rows = element_rows(mass)
        self.assertEqual(len(rows), len(lists["ROOT"]["MASS"]["loader_order"]))
        self.assertEqual([cells[1] for cells in rows],
                         [f'<a href="#body-ROOT-line-{line}">{line}</a>' for line in (7, 6, 5)])
        self.assertEqual(rows[0], ["1", '<a href="#body-ROOT-line-7">7</a>',
                                   "<code>ENGINE</code>: index <code>4</code>, entry <code>ENGINE</code>",
                                   '<span class="num">0.0</span>', '<span class="num">0.2</span>',
                                   '<span class="num">1.0</span>', "<code>0</code> (constant)",
                                   '<span class="num">100.0</span>'])
        self.assertEqual(rows[2][-1], '<span class="num">20.00</span>')
        # Each offset header links to its list's row in "Where each list is stored".
        self.assertEqual(re.findall(r'<th><a href="#body-list-MASS"><code>\+ (0x\w+)</code></a><br><code>(\w+)</code>',
                                    mass), [("0x00", "kind_index"), ("0x04", "second"), ("0x08", "third"),
                                            ("0x0c", "fourth"), ("0x10", "cleared_10"), ("0x14", "first")])
        self.assertIn('<p><a href="#body-list-MASS"><code>+ 0x44</code></a> (<code>mass_sum</code>): '
                      '<span class="num">140.0</span> (<code>0x430c0000</code>), the float32 running total of 3 terms',
                      mass)
        self.assertNotIn("own lines only", mass)
        sphere = elements(page, "ROOT", "COLLISION_SPHERE")
        self.assertIn("2 elements, from the list head (file order).", sphere)
        self.assertEqual([cells[1] for cells in element_rows(sphere)],
                         ['<a href="#body-ROOT-line-9">9</a>', '<a href="#body-ROOT-line-10">10</a>'])
        self.assertEqual(element_rows(sphere)[1][2:], ['<span class="num">0.0</span>', '<span class="num">0.5</span>',
                                                       '<span class="num">-1.0</span>', "<code>0</code> (constant)",
                                                       '<span class="num">0.25</span>'])
        # CHILD's one MASS line is not collapsed; its lists hold its own lines only.
        child = elements(page, "CHILD", "MASS")
        self.assertNotIn("<details>", child)
        self.assertEqual(len(element_rows(child)), 1)
        self.assertIn("These are the body's own lines only: <code>:INHERIT_TYPE</code> on "
                      '<a href="#body-CHILD-line-24">line 24</a> copies from <a href="#body-ROOT">ROOT</a> but never '
                      "writes the list head (<code>+0x20..+0x23</code>) or the total (<code>+0x44..+0x47</code>).",
                      child)
        empty = elements(page, "CHILD", "COLLISION_SPHERE")
        self.assertIn("<p>Empty: the list holds no element. These are the body's own lines only", empty)
        self.assertIn("never writes the list head (<code>+0x28..+0x2b</code>).", empty)
        self.assertEqual(element_rows(empty), [])
        for tag in ("MASS", "COLLISION_SPHERE", "AEROFOIL"):
            self.assertIn("<p>Empty: the list holds no element.", elements(page, "LONE", tag))
        self.assertIn("(<code>0x00000000</code>), the float32 running total of 0 terms", elements(page, "LONE", "MASS"))
        for name, entry in lists.items():
            for tag in ("MASS", "COLLISION_SPHERE", "AEROFOIL"):
                self.assertEqual(len(element_rows(elements(page, name, tag))), len(entry[tag]["loader_order"]),
                                 (name, tag))

    def test_unlisted_mass_word(self):
        _, page = self.build(bodies_json(BODIES.replace(":MASS DRIVER", ":MASS GHOST")))
        self.assertIn("<code>GHOST</code>: no entry matched; the reader returns <code>8</code>",
                      element_rows(elements(page, "CHILD", "MASS"))[0][2])

    def test_mass_total_is_the_float32_sum(self):
        # In float32, 16777216 + 1 rounds back to 16777216 each time; in doubles the sum would be 16777218.
        text = BODIES.replace(":MASS DRIVER 75.0 0.4 0.6 0.0", ":MASS BALLAST 16777216.0 0 0 0\n:MASS BALLAST 1.0 0 0 0\n"
                              ":MASS BALLAST 1.0 0 0 0")
        bodies = bodies_json(text)
        self.assertEqual(bodies["lists"]["CHILD"]["mass_sum"]["bits"], "0x4b800000")
        self.assertNotEqual(f"0x{float32_bits(16777216.0 + 1.0 + 1.0):08x}", "0x4b800000")
        _, page = self.build(bodies)
        self.assertIn('(<code>mass_sum</code>): <span class="num">16777216.0</span> (<code>0x4b800000</code>), the '
                      "float32 running total of 3 terms", elements(page, "CHILD", "MASS"))

    def test_aerofoil_elements_give_their_source_positions_and_derived_words(self):
        _, page = self.build_written()
        root = elements(page, "ROOT", "AEROFOIL")
        self.assertIn("1 element, from the list head (as the loader leaves it).", root)
        self.assertIn("<code>+ 0x18</code> holds <code>+ 0x38</code>", root)
        self.assertIn('<th>:POSITION 1<br><a href="#body-list-AEROFOIL"><code>+ 0x38</code> to <code>+ 0x44</code></a>'
                      '</th>', root)
        self.assertIn('<th>:POSITION 4<br><a href="#body-list-AEROFOIL"><code>+ 0x68</code> to <code>+ 0x74</code></a>'
                      '</th>', root)
        derived = {item["offset"]: item for item in bodies_json()["lists"]["ROOT"]["AEROFOIL"]["loader_order"][0]["derived"]}
        self.assertEqual(sorted(derived), ["0x04", "0x08", "0x0c", "0x10", "0x14"])
        [cells] = element_rows(root)
        self.assertEqual(cells[:4], ["1", '<a href="#body-ROOT-line-15">ROOT line 15</a>',
                                     "<code>REAR_SPOILER</code>: index <code>8</code>, entry <code>REAR_SPOILER</code>",
                                     '<a href="#body-ROOT-line-17">17</a>: <span class="num">-0.9</span> '
                                     '<span class="num">1.03</span> <span class="num">-1.3</span> <code>0</code>'])
        self.assertEqual(cells[6], '<a href="#body-ROOT-line-20">20</a>: <span class="num">-0.9</span> '
                                   '<span class="num">1.17</span> <span class="num">-2.25</span> <code>0</code>')
        # + 0x04's precisions disagree, so each is shown; + 0x08 is the same at all of them; + 0x14 stores 0.
        self.assertEqual(len({item["bits"] for item in derived["0x04"]["by_precision"].values()}), 2)
        self.assertEqual(cells[7], "<br>".join(f'{precision}-bit precision: <span class="num">{item["value"]}</span> '
                                               f'(<code>{item["bits"]}</code>)'
                                               for precision, item in derived["0x04"]["by_precision"].items()))
        self.assertEqual(cells[8], f'<span class="num">{derived["0x08"]["value"]}</span> '
                                   f'(<code>{derived["0x08"]["bits"]}</code>)')
        self.assertEqual(cells[11], "<code>0</code>")
        self.assertEqual(re.findall(r'<th><a href="#body-list-AEROFOIL"><code>\+ (0x\w+)</code></a><br><code>(\w+)</code>',
                                    root), [("0x00", "kind_index"), ("0x04", "derived_04"), ("0x08", "derived_08"),
                                            ("0x0c", "derived_0c"), ("0x10", "derived_10"), ("0x14", "derived_14")])
        # CHILD's element is ROOT's block, copied by :INHERIT_TYPE, with ROOT's stores and derived words.
        [copied] = element_rows(elements(page, "CHILD", "AEROFOIL"))
        self.assertEqual(copied[1], '<a href="#body-ROOT-line-15">ROOT line 15</a><br>copied along CHILD &rarr; ROOT')
        self.assertEqual(copied[2:], cells[2:])

    def test_aerofoil_words_not_established_show_no_number(self):
        # Two equal :POSITION lines give u = 0, so the x87 raises zero divide before every derived store.
        _, page = self.build(bodies_json(BODIES.replace(":POSITION 0.9 1.03 -1.3", ":POSITION -0.9 1.03 -1.3")))
        [cells] = element_rows(elements(page, "ROOT", "AEROFOIL"))
        for cell in cells[7:]:
            self.assertTrue(cell.startswith('<span class="label">not established</span>: the x87 raises zero divide'),
                            cell)
            self.assertNotIn('class="num"', cell)
            self.assertNotIn("<code>", cell)

    def test_loaded_by_links_the_routines_pages_file_sections(self):
        _, page = self.build()
        loaded = page[page.index("<dt>Loaded by</dt>"):page.index("</dl>")]
        for name, va in (("load_body_database", "0051f8d0"), ("copy_body_record", "00520090"),
                         ("find_body_record", "005202b0"), ("derive_body_dimensions", "005206f0")):
            self.assertIn(f'<a href="routines.html#asm-{name}"><code>{name}</code></a> (<code>0x{va}</code>)', loaded)
        self.assertIn("not annotated routines", loaded)

    def test_used_by_cars_block_links_the_cars_page(self):
        _, page = self.build(car_usage=USAGE)
        child = section(page, "CHILD")
        block = child[child.index('<h3 id="body-CHILD-used-by">'):child.index("<h3>Declarations")]
        self.assertEqual(re.findall(r'href="cars\.html#car-(\w+)">\1</a></td><td><a href="cars\.html#'
                                    r'car-store-CAR_BODY_TYPE"><code>CAR_BODY_TYPE</code></a></td><td>'
                                    r'<span class="label">([^<]*)</span>', block),
                         [("COUPE", BYTE_CHECKED.replace("'", "&#x27;")), ("RALLY_CAR", DECLARED)])
        self.assertIn("2 cars.", block)
        self.assertIn('<h3 id="body-ROOT-used-by">Used by cars</h3><p>Not named by any car', section(page, "ROOT"))
        self.assertIn("<code>CAR_BODY_TYPE</code> names it", page)
        _, standalone = self.build()
        self.assertNotIn("used-by", standalone)
        self.assertNotIn("cars.html#", standalone)

    def test_anchors_are_unique_and_every_internal_link_resolves(self):
        _, page = self.build_written(car_usage=USAGE)
        parsed = Links(page)
        self.assertEqual([name for name, count in Counter(parsed.ids).items() if count > 1], [])
        self.assertEqual({item for item in parsed.ids if re.fullmatch(r"body-\w+-list-\w+", item)},
                         {f"body-{name}-list-{tag}" for name in ("ROOT", "CHILD", "LONE")
                          for tag in ("MASS", "COLLISION_SPHERE", "AEROFOIL")})
        internal = [href[1:] for href in parsed.hrefs if href.startswith("#")]
        self.assertTrue(internal)
        self.assertEqual([href for href in internal if href not in parsed.ids], [])
        nav = {page for page, _ in PAGES if page not in (INDEX_PAGE, body_dossier.PAGE)}
        self.assertEqual({href for href in parsed.hrefs if not href.startswith("#") and "#" not in href},
                         nav | set(NOTICE_LINKS))
        self.assertEqual({href.split("#")[0] for href in parsed.hrefs if "#" in href and not href.startswith("#")},
                         {"routines.html", "cars.html"})
        # Every site the page links is one it checks against field-evidence.json.
        linked = {int(href.split("#site-")[1], 16) for href in parsed.hrefs if "#site-" in href}
        self.assertEqual(linked, body_dossier.site_vas())

    def test_notice_revision_nav_and_no_scripts(self):
        _, page = self.build(entrance=True)
        self.assertEqual(page.count(rights_notice()), 1)
        self.assertLess(page.index(rights_notice()), page.index("<h1>"))
        self.assertIn("<dt>Producer revision</dt><dd><code>0123abcd</code> (<code>scripts/body_dossier.py</code>)</dd>",
                      page)
        self.assertIn('<a href="brakes.html">Brakes</a> | <strong>Bodies</strong> | <a href="setups.html">Setups</a> | <a href="pcg.html">', page)
        self.assertIn('<a href="index.html">Explore findings</a>', page)
        self.assertEqual(Links(page).scripts, 0)
        self.assertNotRegex(page.replace(rights_notice(), ""), r"https?://")


class RefusalTests(BodyDossierTestCase):
    def refuse(self, pattern, **kwargs):
        with self.assertRaisesRegex(ValueError, pattern):
            self.build(**kwargs)
        self.assertFalse(self.output.exists())

    def test_duplicate_body_names(self):
        bodies = bodies_json()
        bodies["records"].append(copy.deepcopy(bodies["records"][0]))
        self.refuse("bodies.json has duplicate record name 'ROOT'", bodies=bodies)

    def test_inherit_type_that_names_no_earlier_body(self):
        bodies = bodies_json()
        bodies["records"].reverse()
        self.refuse("'CHILD' inherits 'ROOT', which is not an earlier record", bodies=bodies)

    def test_malformed_records(self):
        bodies = bodies_json()
        del bodies["records"][1]["line"]
        self.refuse(r"bodies.json.records\[1\] has no 'line'", bodies=bodies)
        bodies = bodies_json()
        del bodies["records"][0]["aerofoils"]
        self.refuse(r"bodies.json.records\[0\] has no 'aerofoils'", bodies=bodies)
        self.refuse("bodies.json has no records", bodies={**bodies_json(), "records": []})

    def test_derived_parts_that_disagree_with_the_records(self):
        bodies = bodies_json()
        bodies["effective_fields"]["CHILD"]["fields"]["OPEN_TOP"]["values"] = [1]
        self.refuse("bodies.json effective_fields disagrees with the record declarations", bodies=bodies)
        bodies = bodies_json()
        bodies["records"][0]["fields"]["DIMENSIONS"]["derived"][0] = 9.0
        self.refuse("'ROOT''s DIMENSIONS on line 11 disagrees with what derive_body_dimensions stores", bodies=bodies)
        bodies = bodies_json()
        bodies["records"][0]["fields"]["DIMENSIONS"]["derived_from"] = [9]
        self.refuse("'ROOT''s DIMENSIONS on line 11 disagrees", bodies=bodies)
        bodies = bodies_json()
        bodies["lists"]["CHILD"]["AEROFOIL"]["provenance"] = "own"
        self.refuse("bodies.json lists disagree with the record declarations", bodies=bodies)
        bodies = bodies_json()
        del bodies["lists"]
        self.refuse("bodies.json has no 'lists'", bodies=bodies)
        # A list element whose stores do not match its record's line.
        bodies = bodies_json()
        bodies["lists"]["ROOT"]["MASS"]["elements"][0]["stores"][5]["written"] = "21.00"
        self.refuse("bodies.json lists disagree with the record declarations", bodies=bodies)
        bodies = bodies_json()
        bodies["lists"]["ROOT"]["mass_sum"]["bits"] = "0x430d0000"
        self.refuse("bodies.json lists disagree with the record declarations", bodies=bodies)

    def test_linked_site_missing_from_field_evidence(self):
        self.refuse("These linked body sites are not in field-evidence.json: 0x0051ff54",
                    evidence=[site for site in EVIDENCE if site["va"] != DIMENSIONS_CALL])
        tail = int(body_dossier.LISTS["COLLISION_SPHERE"]["link"]["tail_store"], 16)
        self.refuse("0x00520009", evidence=[site for site in EVIDENCE if site["va"] != tail])

    def test_missing_routine_file_section(self):
        self.refuse("The routines page has no section asm-derive_body_dimensions: derive_body_dimensions.asm, the "
                    "body dimensions routine", selected=self.selected_without("derive_body_dimensions.asm"))

    def test_routine_file_that_starts_elsewhere(self):
        selected = self.selected_without("find_body_record.asm",
                                         "; Analyst label: find_body_record; export span 0x005202b4..0x005202e8")
        self.refuse("find_body_record.asm, the body lookup routine this page links to, starts at 0x005202b4, not "
                    "0x005202b0", selected=selected)

    def test_usage_naming_an_unknown_body(self):
        usage = copy.deepcopy(USAGE)
        usage["bodies"]["GONE"] = [("COUPE", "CAR_BODY_TYPE", BYTE_CHECKED)]
        self.refuse("The cars name bodies records that are not in the database: GONE", car_usage=usage)
        self.refuse("The cars' reverse index has no bodies entry", car_usage={"engines": {}})

    def test_pe_without_sha256(self):
        with self.assertRaisesRegex(ValueError, "PE metadata has no sha256"):
            body_dossier.build(self.write("bodies.json", bodies_json()), self.write("pe.json", {}), self.output,
                               evidence_path=self.write("evidence.json", EVIDENCE))
        self.assertFalse(self.output.exists())

    def test_source_hash_and_parse_checks(self):
        self.refuse("BODYDATA.DAT not found under", game_dir=self.root / "empty-game")
        self.refuse("does not match bodies.json's SHA-256", game_dir=self.write_game())
        # Same bytes as bodies.json's hash, but records that differ from them.
        changed = BODIES.replace(":OPEN_TOP 1", ":OPEN_TOP 0")
        bodies = bodies_json()
        bodies["sha256"] = hashlib.sha256(changed.replace("\n", "\r\n").encode()).hexdigest()
        self.refuse("bodies.json records differ from parsing DATA/ASCII/CARS/BODYDATA.DAT", bodies=bodies,
                    game_dir=self.write_game(changed))


class CommandTests(BodyDossierTestCase):
    def test_writes_the_page_and_fails_loudly(self):
        bodies = bodies_json()
        bodies["sha256"] = hashlib.sha256(BODIES.replace("\n", "\r\n").encode()).hexdigest()
        path = self.write("bodies.json", bodies)
        game_dir = self.write_game()
        result = subprocess.run([sys.executable, str(SCRIPT), "--bodies", str(path), "--game", str(game_dir),
                                 "--output", str(self.output)], capture_output=True, text=True, check=False)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"Wrote 3 bodies to {self.output}", result.stdout)
        page = self.output.read_text(encoding="utf-8")
        self.assertIn('id="body-store-OBJECT_3D_SHAPE"', page)
        self.assertIn('<span class="num">0.42, 0.42</span>', page)
        result = subprocess.run([sys.executable, str(SCRIPT), "--bodies", str(self.root / "missing.json"),
                                 "--game", str(game_dir), "--output", str(self.root / "other.html")],
                                capture_output=True, text=True, check=False)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("body_dossier.py: Body database (run scripts/text_database.py first) not found", result.stderr)
        self.assertFalse((self.root / "other.html").exists())


if __name__ == "__main__":
    unittest.main()
