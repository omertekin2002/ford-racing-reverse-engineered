"""Generate the offline "Bodies" research page, bodies.html.

Inputs, all produced elsewhere and only read here:
  * bodies.json from scripts/text_database.py: `records`, `effective_fields` (effective_body_fields()), `lists`
    (resolve_body_lists()) and the BODYDATA.DAT path and SHA-256. The page recomputes `effective_fields` and `lists`
    from `records` and refuses any difference, so it shows nothing bodies.json does not already establish.
  * BODYDATA.DAT itself under the extracted game directory (when passed via `--game` / `game_dir`, as the CLI default
    and scripts/build_research.py do), verified against bodies.json's SHA-256 and parsed again with the tag registry
    (analysis/tags.json); it must give bodies.json's records exactly. Its tokens are then shown exactly as written
    (`20.00`, `0.42,`), which the parsed numbers no longer record.
  * analysis/selected/field-evidence.json: the byte-checked sites the page links to on the routines page.
  * analysis/selected/*.asm: the disassembly files the routines page (scripts/routine_index.py) gives a section each,
    asm-<file stem>. The body loader, record copy, lookup and derive_body_dimensions are exported there
    (load_body_database.asm, copy_body_record.asm, find_body_record.asm, derive_body_dimensions.asm) but are not
    annotated routines in analysis/annotated/status.json, so the page links those file sections, as the brake page
    does.
  * analysis/pe-metadata.json: the executable's identity.

The page is a static HTML file with inline CSS, no JavaScript and no external resources other than the rights-holder
notice's two links. It has:
  * a "Loaded by" line linking the body loader, record copy, lookup and derive_body_dimensions to their file sections
    on routines.html;
  * a "Where each field is stored" table: one row per tag in BODY_FIELD_STORES, in payload offset order, with the id
    body-store-<TAG>: the payload offsets it writes, their width and Fr3BodyRecord field (analyst labels), its
    `cmp eax, <id>` dispatch site (and the selecting jg after a range compare), the load of the record it writes
    through, and per offset the reader call (with DIMENSIONS's spill and reload, and OBJECT_3D_SHAPE's string read
    and copy) and the store, each linked to routines.html#site-<va>. DIMENSIONS's row also gives its all-zero test and
    its call of derive_body_dimensions;
  * a "Where each list is stored" table: one row per list tag, MASS, COLLISION_SPHERE and AEROFOIL, with the id
    body-list-<TAG>: its dispatch compare and selecting jump, its handler, the element's size and struct (an analyst
    label), the record offsets the handler writes (the list head among them) and whether it links each element at
    the head or appends it at the tail, each linked like the store rows;
  * a paragraph on INHERIT_TYPE from BODY_COPY: its byte-checked path and copy, and, from the data, how many bodies
    declare it and which fields the copy writes always, only when the record's own is empty, or never;
  * a summary table and one section per body, body-<name>, with its declarations exactly as written, in line order,
    each row with the id body-<name>-line-<n>; runs of MASS or COLLISION_SPHERE lines sit in a collapsed <details>
    block. A DIMENSIONS declared as 0, 0, 0 gives the values derive_body_dimensions stores instead, labelled
    "recomputed by derive_body_dimensions", with the COLLISION_SPHERE lines they come from. Each section then gives
    its list element counts, its element tables and, for a body with :INHERIT_TYPE, its parent and an "Effective
    fields" table (body-<name>-effective) from effective_fields: each field's value and where it comes from (its own
    line, or copied from body-<source>-line-<n> along its path, or zero-filled), with the declarations the copy
    overwrote or kept.

The element tables, body-<name>-list-<TAG>, are built from `lists` alone, one row per element of the list as the
loader leaves it, from the head (or an "empty" line), each row linked to its source line and each offset header to
its body-list-<TAG> row:
  * MASS (reverse file order) and COLLISION_SPHERE (file order): what the handler stores at each element offset, as
    `stores` gives it: the MASS word with the BODY_MASS_KINDS index the enum reader returns and the entry it matched
    (or that none did), each number as written and each constant. Under MASS, the record's + 0x44 total (`mass_sum`)
    as value and float32 bits with its term count. For an inheriting body both say they hold its own lines only, as
    :INHERIT_TYPE's copy leaves the list heads and + 0x44 alone (`copy_leaves`). Tables of more than one row sit in a
    collapsed <details> block.
  * AEROFOIL (`loader_order`): each element's source record and block line (with the path it was copied along, for an
    element :INHERIT_TYPE copied), the :TYPE word's kind_index and the four :POSITION lines as stored, from the source
    block's element, and the derived + 0x04 and + 0x08 to + 0x14 as the element carries them: one value where every x87
    precision gives the same, each precision's where they differ, and no number where they are not established.

Given the cars' reverse index (text_database.car_usage(), as scripts/build_research.py passes it), each body section
also gets a "Used by cars" block, body-<name>-used-by: the cars whose CAR_BODY_TYPE names the body, in CARDATA.DAT
order, each linked to cars.html#car-<name> and cars.html#car-store-CAR_BODY_TYPE with the reference's basis. Without
it, as from the command line, the page has no such block.

Values are shown as declared or as stored by byte-checked code: no units, physics or menu meaning are claimed.

The script refuses to write the page, and exits non-zero, when an input is missing or malformed: `records` that are
not a list, a record without `type`, `line`, `fields`, `repeated` or `aerofoils`, duplicate body names, an
:INHERIT_TYPE that does not name an earlier body, a DIMENSIONS declared as zeros, `effective_fields` or `lists`
that differ from what the records give, a BODYDATA.DAT that does not match bodies.json, a linked site missing from field-evidence.json, PE metadata
without `sha256`, or a body routine whose disassembly file (and so its asm-<stem> section on the routines page) is
missing or does not start at its entry VA.
"""
import argparse
import hashlib
import json
from pathlib import Path

from dossier_common import (STYLE, anchor, check_car_users, check_fields, check_pe, e, line_anchor, link, load_json,
                            page_start, producer_revision, site_link, used_by_scope, used_by_section)
from record_dossier import EXTRA_STYLE, sites_html
import routine_index
from text_database import (AEROFOIL_NOT_ESTABLISHED, BODY_AEROFOIL_ELEMENT, BODY_AEROFOIL_KINDS, BODY_COPIED_ONLY,
                           BODY_COPY, BODY_DIMENSIONS_HELPER, BODY_FIELD_STORES, BODY_LIST_ELEMENTS, BODY_LOADER_SPAN,
                           BODY_LOOKUP, BODY_MASS_KINDS, BODY_RECORD_SIZE, BODY_WIDTHS, REPO_ROOT, ZERO_FILLED,
                           body_copy_kinds, body_derived_dimensions, body_zero_dimensions, effective_body_fields,
                           lines_of, load_known_tags, parse_bodies, require, resolve_body_lists)

PAGE = "bodies.html"
PREFIX = "body"
DATABASE = "bodies"
SOURCE_FILE = "BODYDATA.DAT"
DEFAULT_INPUT = REPO_ROOT / "artifacts/text-databases/bodies.json"
DEFAULT_GAME = REPO_ROOT / "inputs/extracted/Program_Executable_Files"
EVIDENCE = REPO_ROOT / "analysis/selected/field-evidence.json"
SELECTED = REPO_ROOT / "analysis/selected"
TAGS = REPO_ROOT / "analysis/tags.json"
# The body routines the page links, by role: the disassembly file whose section on the routines page it links, and
# the entry VA that file's export span must start at.
ROUTINE_FILES = {"load": ("load_body_database.asm", BODY_LOADER_SPAN[0]),
                 "copy": ("copy_body_record.asm", BODY_COPY["span"][0]),
                 "lookup": ("find_body_record.asm", int(BODY_LOOKUP["routine"], 16)),
                 "dimensions": ("derive_body_dimensions.asm", BODY_DIMENSIONS_HELPER["span"][0])}
# The list tags, in the order the page shows them, and their handler maps.
LISTS = {"MASS": BODY_LIST_ELEMENTS["MASS"], "COLLISION_SPHERE": BODY_LIST_ELEMENTS["COLLISION_SPHERE"],
         BODY_AEROFOIL_ELEMENT["tag"]: BODY_AEROFOIL_ELEMENT}
# Runs of these list lines are collapsed on the page: the demo has 1,330 MASS and 336 COLLISION_SPHERE lines.
COLLAPSED = ("MASS", "COLLISION_SPHERE")
WIDTH_TEXT = {"byte": "byte", "dword": "dword", "name": f"name (0x{BODY_WIDTHS['name']:x} bytes)"}
COPY_TEXT = {"copied": "copied", "copied when empty": "copied only when the body's own is empty",
             "not copied": "never copied"}
WIDE_STYLE = (".wide { overflow-x: auto; }\ndd code { overflow-wrap: anywhere; }\n"
              ".recomputed { background: #eef6ee; border-left: 4px solid #4a9a4a; padding: 0.1em 0.5em; }\n")
# The enum tables whose entries the element tables name for a kind_index.
KINDS = {"MASS": BODY_MASS_KINDS, BODY_AEROFOIL_ELEMENT["tag"]: BODY_AEROFOIL_KINDS}
SCOPE = ("Scope: values are shown exactly as declared in <code>BODYDATA.DAT</code>, in line order, or, where the "
         "loader's byte-checked code replaces them, as it stores them: a <code>DIMENSIONS</code> declared as "
         "<code>0 0 0</code> and the fields <code>:INHERIT_TYPE</code> copies. The meaning, units and physics of the "
         "values are not established. The <code>MASS</code>, <code>COLLISION_SPHERE</code> and <code>AEROFOIL</code> "
         "lines are shown as written, and each body's list elements are tabulated as <code>bodies.json</code> gives "
         "them: what the handler stores at each element offset, the <code>+ 0x44</code> total of the "
         "<code>MASS</code> lines, and the <code>AEROFOIL</code> words derived from the <code>:POSITION</code> lines. "
         "Nothing else is computed from them, and their field names are analyst labels.")


def store_anchor(tag):
    """The id of body tag `tag`'s row in the "Where each field is stored" table."""
    return anchor(PREFIX, "store", tag)


def list_anchor(tag):
    """The id of list tag `tag`'s row in the "Where each list is stored" table."""
    return anchor(PREFIX, "list", tag)


def elements_anchor(name, tag):
    """The id of body `name`'s element table for list tag `tag`."""
    return anchor(PREFIX, name, f"list-{tag}")


def effective_anchor(name):
    """The id of body `name`'s "Effective fields" table."""
    return anchor(PREFIX, name, "effective")


def body_tags():
    """The tags in BODY_FIELD_STORES, in payload order of their lowest offset (+0x00 to +0x5c)."""
    return sorted(BODY_FIELD_STORES,
                  key=lambda tag: min(int(offset, 16) for offset in BODY_FIELD_STORES[tag]["offsets"]))


def store_vas(store):
    """A store's sites in the order its row lists them: record load, reads, spill and reload, string copy, store."""
    keys = ("record", "size", "buffer", "read", "spill", "reload", "source", "destination")
    return [store[key] for key in keys if key in store] + list(store["sites"])


def copy_site_vas():
    """The INHERIT_TYPE path's sites the page links: its compare and jg, the parent name read, the lookup call, the copy
    call and the parent's store at + 0x18."""
    return [BODY_COPY["compare"], BODY_COPY["after_range"], BODY_COPY["read_name"]["call"],
            BODY_COPY["find_parent"]["call"], BODY_COPY["call"], BODY_COPY["parent_store"]["site"]]


def list_site_vas(entry):
    """A list tag's linked sites: compare, selecting jump, handler, record writes and its tail store, if any."""
    vas = [entry["compare"], entry.get("select") or entry["after_range"], entry["handler"]]
    vas += [write["site"] for write in entry["record_writes"].values()]
    return vas + ([entry["link"]["tail_store"]] if "tail_store" in entry["link"] else [])


def site_vas():
    """Every byte-checked site the page links."""
    vas = set(copy_site_vas())
    for entry in BODY_FIELD_STORES.values():
        vas |= {entry["compare"], *([entry["after_range"]] if "after_range" in entry else [])}
        vas |= {va for store in entry["offsets"].values() for va in store_vas(store)}
        if "when_zero" in entry:
            zero = entry["when_zero"]
            vas |= {zero["bits"], *zero["tests"], *zero["skips"], zero["record"], zero["call"]}
    for entry in LISTS.values():
        vas |= set(list_site_vas(entry))
    return {int(va, 16) for va in vas}


def check_sites(evidence):
    """Refuse a linked body site that field-evidence.json, which the routines page anchors, lacks."""
    require(isinstance(evidence, list) and all(isinstance(site, dict) and isinstance(site.get("va"), int)
                                               for site in evidence), "field-evidence.json must be a list of sites")
    missing = sorted(site_vas() - {site["va"] for site in evidence})
    require(not missing, "These linked body sites are not in field-evidence.json: "
                         + ", ".join(f"0x{va:08x}" for va in missing))


def check_routine_files(files):
    """Refuse a body routine whose disassembly file is missing or starts elsewhere; return {role: file name}.

    files is routine_index.disassembly_files() of the directory the routines page indexes: it gives every one of them
    a section, asm-<file stem>, which the page links.
    """
    spans = {item["name"]: item["start"] for item in files}
    found = {}
    for role, (name, va) in ROUTINE_FILES.items():
        require(name in spans, f"The routines page has no section {routine_index.file_anchor(name)}: {name}, the body "
                               f"{role} routine this page links to, is not among the disassembly files")
        require(spans[name] == va, f"{name}, the body {role} routine this page links to, starts at "
                                   f"0x{spans[name]:08x}, not 0x{va:08x}")
        found[role] = name
    return found


def check_records(database, label="bodies.json"):
    """Check what the page and the cars page read from bodies.json's records: named, ordered and inheriting only from
    an earlier body. scripts/car_page.py reads only this; build() also checks the derived parts with check_derived()."""
    check_fields(database, {"source": str, "sha256": str, "records": list}, label)
    require(database["records"], f"{label} has no records")
    names = set()
    for i, record in enumerate(database["records"]):
        where = f"{label}.records[{i}]"
        check_fields(record, {"type": str, "line": int, "fields": dict, "repeated": dict, "aerofoils": list}, where)
        name = record["type"]
        require(name not in names, f"{label} has duplicate record name {name!r}")
        for tag, field in record["fields"].items():
            check_fields(field, {"line": int, "values": list}, f"{where}.fields.{tag}")
        inherit = record["fields"].get("INHERIT_TYPE")
        if inherit is not None:
            parent = inherit["values"][0] if len(inherit["values"]) == 1 else None
            require(parent in names, f"{label}: {name!r} inherits {parent!r}, which is not an earlier record")
        for tag in COLLAPSED:
            require(isinstance(record["repeated"].get(tag), list), f"{where}.repeated has no {tag} list")
        names.add(name)


def normalized(value):
    """`value` as JSON gives it back, so computed tuples compare with loaded lists, and 1 with 1.0 does not."""
    return json.dumps(value, sort_keys=True, allow_nan=False)


def check_derived(database):
    """Refuse a recomputed DIMENSIONS, `effective_fields` or `lists` that differ from what text_database.py derives from
    the records."""
    check_fields(database, {"effective_fields": dict, "lists": dict}, "bodies.json")
    records = database["records"]
    for record in records:
        field = record["fields"].get("DIMENSIONS")
        if field is None or not body_zero_dimensions(field["values"]):
            continue
        above = [item for item in record["repeated"]["COLLISION_SPHERE"] if item["line"] < field["line"]]
        expected = body_derived_dimensions(above)
        require(normalized({key: field.get(key) for key in expected}) == normalized(expected),
                f"bodies.json: {record['type']!r}'s DIMENSIONS on line {field['line']} disagrees with what "
                "derive_body_dimensions stores from its COLLISION_SPHERE lines (rerun scripts/text_database.py)")
    require(normalized(database["effective_fields"]) == normalized(effective_body_fields(records)),
            "bodies.json effective_fields disagrees with the record declarations (rerun scripts/text_database.py)")
    require(normalized(database["lists"]) == normalized(resolve_body_lists(records)),
            "bodies.json lists disagree with the record declarations (rerun scripts/text_database.py)")


def written_tokens(database, data, known_tags):
    """Check BODYDATA.DAT's bytes against bodies.json and return {line: [written value tokens]} for every line.

    Refuses a hash mismatch, and records that differ from parsing the bytes again, so each declaration's tokens are
    the ones its parsed values came from.
    """
    require(hashlib.sha256(data).hexdigest() == database["sha256"],
            f"{database['source']} does not match bodies.json's SHA-256 (rerun scripts/text_database.py)")
    require(normalized(parse_bodies(data, known_tags)) == normalized(database["records"]),
            f"bodies.json records differ from parsing {database['source']} (rerun scripts/text_database.py)")
    return {line: tokens[1:] for line, tokens in lines_of(data) if tokens}


def file_link(name):
    """A link to a disassembly file's section on the routines page, showing its label."""
    stem = Path(name).stem
    return f'<a href="routines.html#{e(routine_index.file_anchor(name))}"><code>{e(stem)}</code></a>'


def routine_ref(role):
    name, va = ROUTINE_FILES[role]
    return f"{file_link(name)} (<code>0x{va:08x}</code>)"


def line_link(name, line, text=None):
    """A link to row `line` of body `name`'s declarations."""
    return f'<a href="#{e(line_anchor(PREFIX, name, line))}">{e(text or f"line {line}")}</a>'


def shown(values, written, line):
    """A declaration's values: its tokens as written when BODYDATA.DAT was read, else its parsed values."""
    tokens = written[line] if written and line in written else [str(item) for item in values]
    return f'<span class="num">{e(" ".join(tokens))}</span>'


def offsets_html(entry, key):
    """One line per payload offset a tag writes, by `key`: the offset itself, its width or its field."""
    lines = []
    for offset, store in entry["offsets"].items():
        if key == "offset":
            lines.append(f"<code>+ {e(offset)}</code>")
        elif key == "field":
            lines.append(f"<code>{e(store['field'])}</code>")
        else:
            lines.append(e(WIDTH_TEXT[store["width"]]))
    return "<br>".join(lines)


def read_html(store):
    """How one stored value is read: its reader call, with its spill and reload or string read and copy."""
    if store["reader"] == "constant":
        return f'constant <code>{e(store["value"])}</code>'
    if store["reader"] == "string":
        return (f'name of up to <code>0x{BODY_WIDTHS["name"]:x}</code> bytes: size {site_link(int(store["size"], 16))}, '
                f'buffer {site_link(int(store["buffer"], 16))}, string read {site_link(int(store["read"], 16))}; '
                f'string copy from {site_link(int(store["source"], 16))} to '
                f'{site_link(int(store["destination"], 16))}')
    text = f'{e(store["reader"])} reader {site_link(int(store["read"], 16))}'
    if "spill" in store:
        text += f', spill {site_link(int(store["spill"], 16))}, reload {site_link(int(store["reload"], 16))}'
    return text


def when_zero_html(entry):
    """DIMENSIONS's all-zero test and its call of derive_body_dimensions."""
    zero = entry["when_zero"]
    return (f'<br>All three zero but for their sign bits (mask {site_link(int(zero["bits"], 16))}; tests '
            f'{sites_html(zero["tests"])}; skips {sites_html(zero["skips"])}): the record '
            f'({site_link(int(zero["record"], 16))}) is passed to {routine_ref("dimensions")} at '
            f'{site_link(int(zero["call"], 16))}, which rewrites <code>+ 0x4c</code> to <code>+ 0x58</code> from the '
            "record's <code>COLLISION_SPHERE</code> list as it stands then.")


def store_section():
    """The table of where the body loader stores each tag, linked to its byte-checked sites.

    Each row has the id store_anchor(tag), one per BODY_FIELD_STORES tag in payload offset order.
    """
    rows = []
    for tag in body_tags():
        entry = BODY_FIELD_STORES[tag]
        compare = site_link(int(entry["compare"], 16))
        if "after_range" in entry:
            compare += f', then <code>jg</code> {site_link(int(entry["after_range"], 16))}'
        records = "<br>".join(f"<code>+ {e(offset)}</code>: {site_link(int(store['record'], 16))}"
                              for offset, store in entry["offsets"].items())
        reads = "<br>".join(f"<code>+ {e(offset)}</code>: {read_html(store)}"
                            for offset, store in entry["offsets"].items())
        stores = "<br>".join(f"<code>+ {e(offset)}</code>: {sites_html(store['sites'])}"
                             for offset, store in entry["offsets"].items())
        if "when_zero" in entry:
            stores += when_zero_html(entry)
        rows.append(f'<tr id="{e(store_anchor(tag))}"><td><code>{e(tag)}</code></td>'
                    f'<td>{offsets_html(entry, "offset")}</td><td>{offsets_html(entry, "width")}</td>'
                    f'<td>{offsets_html(entry, "field")}</td>'
                    f'<td><code>cmp eax, 0x{entry["id"]:x}</code> {compare}</td><td>{records}</td><td>{reads}</td>'
                    f"<td>{stores}</td></tr>")
    return ('<h2 id="field-stores">Where each field is stored</h2>'
            f'<p>The loader {routine_ref("load")} keeps the <code>0x{BODY_RECORD_SIZE:x}</code>-byte record it is '
            "filling in a stack slot and loads it into a register before each store. Each row gives the payload "
            "offsets a tag writes, their width and <code>Fr3BodyRecord</code> field (an analyst label for the tag's "
            "first, second or third value), the tag-ID compare that selects the handler, the record load, how each "
            "value is read and where it is stored, each linked to its byte-checked site on the routines page. Where "
            "the compare is a range compare, the handler is selected by the <code>jg</code> after its "
            "<code>jge</code> not jumping.</p>"
            '<div class="wide"><table><tr><th>Tag</th><th>Offsets</th><th>Width</th><th>Field</th><th>Compare</th>'
            f'<th>Record</th><th>Read</th><th>Store</th></tr>{"".join(rows)}</table></div>')


def list_section():
    """The table of how the loader keeps each list tag's elements: one row (body-list-<TAG>) per list tag."""
    rows = []
    for tag, entry in LISTS.items():
        compare = site_link(int(entry["compare"], 16))
        if "select" in entry:
            compare += f', then jump {site_link(int(entry["select"], 16))}'
        else:
            compare += f', then <code>jg</code> {site_link(int(entry["after_range"], 16))}'
        element = entry["element"]
        link_ = entry["link"]
        writes = "<br>".join(f'<code>+ {e(offset)}</code> (<code>{e(write["field"])}</code>): '
                             f'{site_link(int(write["site"], 16))}' for offset, write in entry["record_writes"].items())
        if link_["at"] == "head":
            linked = (f'at the head: the record\'s <code>+ {e(link_["record_offset"])}</code> holds the newest '
                      "element, so the list runs in reverse file order")
        else:
            linked = (f'at the tail (stored at {site_link(int(link_["tail_store"], 16))} after a walk, or at the '
                      f'head while <code>+ {e(link_["record_offset"])}</code> is 0), so the list runs in file order')
        rows.append(f'<tr id="{e(list_anchor(tag))}"><td><code>{e(tag)}</code></td>'
                    f'<td><code>cmp eax, 0x{entry["id"]:x}</code> {compare}</td>'
                    f'<td>{site_link(int(entry["handler"], 16))}</td>'
                    f'<td><code>0x{element["size"]:x}</code> bytes, <code>{e(element["struct"])}</code></td>'
                    f'<td><code>+ {e(link_["record_offset"])}</code></td><td>{writes}</td><td>{linked}</td></tr>')
    return ('<h2 id="list-stores">Where each list is stored</h2>'
            "<p>A <code>MASS</code> or <code>COLLISION_SPHERE</code> line, or an <code>AEROFOIL</code> block, does "
            "not store into the record's fields: its handler fills a new element and links it into a list whose head "
            "is a record offset. Each row gives the compare and jump that select the handler, its first instruction, "
            "the element's size and struct (an analyst label), the record offset of the list head, every record "
            "offset the handler writes and how it links the element, each linked to its byte-checked site on the "
            "routines page. Each body's section tabulates its elements, element offset by element offset, as "
            "<code>bodies.json</code> gives them.</p>"
            '<div class="wide"><table><tr><th>Tag</th><th>Compare</th><th>Handler</th><th>Element</th>'
            f'<th>List head</th><th>Record writes</th><th>Linked</th></tr>{"".join(rows)}</table></div>')


def inheriting(records):
    return [record for record in records if "INHERIT_TYPE" in record["fields"]]


def inherit_section(database):
    """The paragraph on INHERIT_TYPE: its byte-checked path and copy, and what the data says about it."""
    kinds = body_copy_kinds()
    found = inheriting(database["records"])
    groups = {kind: ", ".join(f'<a href="#{e(store_anchor(tag))}"><code>{e(tag)}</code></a>'
                              for tag in body_tags() if kinds[tag] == kind)
              for kind in COPY_TEXT}
    copied_only = ", ".join(f"<code>+ {e(offset)}</code>" for offset in BODY_COPIED_ONLY)
    count = len(found)
    data = (f"{count} of the {len(database['records'])} bodies in <code>{SOURCE_FILE}</code> "
            f"declare{'s' if count == 1 else ''} <code>:INHERIT_TYPE</code>; each has an <em>Effective fields</em> "
            "table below, from <code>bodies.json</code>'s <code>effective_fields</code>, which replays the loader in "
            "file order." if found else
            f"No body in <code>{SOURCE_FILE}</code> declares <code>:INHERIT_TYPE</code>, so no body's values depend "
            "on the copy.")
    warnings = sum(len(entry["warnings"]) for entry in database["effective_fields"].values())
    return ('<h2 id="inheritance">Inheritance</h2>'
            f'<p><code>:INHERIT_TYPE</code> (<code>cmp eax, 0x{BODY_COPY["id"]:x}</code> '
            f'{site_link(int(BODY_COPY["compare"], 16))}, then <code>jg</code> '
            f'{site_link(int(BODY_COPY["after_range"], 16))}) reads the parent\'s name '
            f'({site_link(int(BODY_COPY["read_name"]["call"], 16))}), looks it up with {routine_ref("lookup")} '
            f'({site_link(int(BODY_COPY["find_parent"]["call"], 16))}), calls the record copy {routine_ref("copy")} '
            f'({site_link(int(BODY_COPY["call"], 16))}) and stores the parent at <code>+ '
            f'{e(BODY_COPY["parent_store"]["offset"])}</code> ({site_link(int(BODY_COPY["parent_store"]["site"], 16))}). '
            "That path and copy are byte-checked. The copy overwrites whatever the body declared before the line "
            f"with the parent's value for {groups['copied']}, and also {copied_only}, which no tag stores; it copies "
            f"{groups['copied when empty']} only when the body's own name is empty, and never writes "
            f"{groups['not copied']}. Before copying <code>MODEL_CD_FACTOR</code> and "
            "<code>MODEL_DOWNFORCE_FACTOR</code> it calls a \"Possibly overwriting\" warning when the body's own value "
            f"is above 0.0; {warnings} of the copies here would. It copies the parent's <code>AEROFOIL</code> list "
            "only when the body's own is empty, and never writes the <code>MASS</code> or <code>COLLISION_SPHERE</code> "
            "list heads, so those lists hold the body's own lines alone. A declaration after the line is stored over "
            f"the copied value as usual. {data}</p>")


def dimensions_html(name, field):
    """A DIMENSIONS declared as zeros: what derive_body_dimensions stores in their place, and from which lines."""
    if "recomputed_by" not in field:
        return ""
    values = ", ".join(f'<span class="num">{e(value)}</span> (<code>{e(bits)}</code>)'
                       for value, bits in zip(field["derived"], field["derived_bits"], strict=True))
    lines = ", ".join(line_link(name, line, str(line)) for line in field["derived_from"])
    source = (f'<code>COLLISION_SPHERE</code> line{"s" if len(field["derived_from"]) != 1 else ""} {lines}'
              if field["derived_from"] else "no <code>COLLISION_SPHERE</code> line")
    return (f'<div class="recomputed"><span class="label">recomputed by <code>derive_body_dimensions</code></span> '
            f'({routine_ref("dimensions")}): it stores {values} at <code>+ 0x4c</code>, <code>+ 0x50</code> and '
            f'<code>+ 0x54</code>, and <code>{e(field["derived_58"])}</code> at <code>+ 0x58</code>, from {source} '
            "above it.</div>")


def declaration_items(record, written):
    """[(line, tag, values HTML, run kind)] for every declaration of the record, in line order."""
    name = record["type"]
    items = []
    for tag, field in record["fields"].items():
        if tag == "INHERIT_TYPE":
            html = (f'parent {link(PREFIX, field["values"][0])}; the record copy runs here (see '
                    f'<a href="#{e(effective_anchor(name))}">Effective fields</a>)')
        else:
            html = shown(field["values"], written, field["line"])
            if tag == "DIMENSIONS":
                html += dimensions_html(name, field)
        items.append((field["line"], f":{tag}", html, None))
    for tag in COLLAPSED:
        for item in record["repeated"][tag]:
            items.append((item["line"], f":{tag}", shown(item["values"], written, item["line"]), tag))
    for block in record["aerofoils"]:
        last = block["declarations"][-1]["line"] if block["declarations"] else block["line"]
        items.append((block["line"], ":AEROFOIL", f"opens a block, to line {e(last)}", None))
        for declaration in block["declarations"]:
            items.append((declaration["line"], f':{declaration["tag"]}',
                          shown(declaration["values"], written, declaration["line"]) + " (in the block)", None))
    return sorted(items, key=lambda item: item[0])


def declarations_html(record, written):
    """The record's declarations as tables in line order; each run of MASS or COLLISION_SPHERE lines sits in a closed
    <details> block, so the page stays short while every line keeps its row id."""
    name = record["type"]
    groups = []
    for item in declaration_items(record, written):
        if groups and item[3] and groups[-1][0] == item[3]:
            groups[-1][1].append(item)
        else:
            groups.append((item[3], [item]))

    def table(items):
        body = "".join(f'<tr id="{e(line_anchor(PREFIX, name, line))}"><td>{e(line)}</td><td><code>{e(tag)}</code></td>'
                       f"<td>{html}</td></tr>" for line, tag, html, _ in items)
        return f'<div class="wide"><table><tr><th>Line</th><th>Tag</th><th>Values</th></tr>{body}</table></div>'

    parts, plain = [], []
    for kind, items in groups:
        if kind is None or len(items) == 1:
            plain.extend(items)
            continue
        if plain:
            parts.append(table(plain))
            plain = []
        parts.append(f"<details><summary>{len(items)} <code>:{e(kind)}</code> lines, {e(items[0][0])} to "
                     f"{e(items[-1][0])}</summary>{table(items)}</details>")
    if plain:
        parts.append(table(plain))
    return "".join(parts) if parts else "<p>No declarations.</p>"


def lists_html(record, lists):
    """The record's list element counts, and where its AEROFOIL list's elements come from."""
    name = record["type"]
    resolved = lists[name]
    rows = []
    for tag in COLLAPSED:
        count = len(record["repeated"][tag])
        rows.append(f'<tr><td><a href="#{e(list_anchor(tag))}"><code>{e(tag)}</code></a></td><td>{count}</td>'
                    f"<td>{count} element{'' if count == 1 else 's'}, from the body's own lines</td></tr>")
    aerofoil = resolved["AEROFOIL"]
    own = len(record["aerofoils"])
    elements = aerofoil["loader_order"]
    if aerofoil["provenance"] in ("copied", "both"):
        sources = ", ".join(line_link(element["record"], element["line"], f'{element["record"]} line {element["line"]}')
                            for element in elements if element["record"] != name)
        held = (f"{len(elements)} element{'' if len(elements) == 1 else 's'}, from the head: copied by "
                f"<code>:INHERIT_TYPE</code> from the blocks at {sources}")
        if aerofoil["provenance"] == "both":
            held += " and the body's own blocks"
    elif elements:
        held = f"{len(elements)} element{'' if len(elements) == 1 else 's'}, from the body's own blocks"
    else:
        held = "empty"
    rows.append(f'<tr><td><a href="#{e(list_anchor("AEROFOIL"))}"><code>AEROFOIL</code></a></td><td>{own}</td>'
                f"<td>{held}</td></tr>")
    return ('<h3>Lists</h3><div class="wide"><table><tr><th>Tag</th><th>Own lines or blocks</th>'
            "<th>List as the loader leaves it</th></tr>" + "".join(rows) + "</table></div>"
            + "".join(elements_html(name, tag, resolved) for tag in COLLAPSED)
            + aerofoil_elements_html(name, lists))


def offset_header(tag, offset, field=None):
    """A column header naming element offset `offset` of list `tag`, linked to the tag's "Where each list is stored"
    row, with its field (an analyst label) under it."""
    text = f'<a href="#{e(list_anchor(tag))}"><code>+ {e(offset)}</code></a>'
    return f"<th>{text}<br><code>{e(field)}</code></th>" if field else f"<th>{text}</th>"


def kind_html(tag, stored):
    """A kind_index store: the word as written, the index the enum reader returns and the entry it matched."""
    if stored["listed"]:
        entry = KINDS[tag]["words"][stored["stored"]][0]
        return (f'<code>{e(stored["word"])}</code>: index <code>{e(stored["stored"])}</code>, entry '
                f"<code>{e(entry)}</code>")
    return (f'<code>{e(stored["word"])}</code>: no entry matched; the reader returns '
            f'<code>{e(stored["returned"])}</code>')


def stored_html(tag, stored):
    """What one element offset holds, as `stores` gives it: a kind_index, a number as written or a constant."""
    if "word" in stored:
        return kind_html(tag, stored)
    if "written" in stored:
        return f'<span class="num">{e(stored["written"])}</span>'
    return f'<code>{e(stored["stored"])}</code> (constant)'


def element_heading(name, tag, count, order):
    """The heading of body `name`'s element table for `tag`, body-<name>-list-<TAG>, and its row order."""
    return (f'<h4 id="{e(elements_anchor(name, tag))}"><a href="#{e(list_anchor(tag))}"><code>{e(tag)}</code></a> '
            + (f"elements</h4><p>{count} element{'' if count == 1 else 's'}, from the list head ({order})."
               if count else "elements</h4><p>Empty: the list holds no element."))


def elements_html(name, tag, resolved):
    """Body `name`'s MASS or COLLISION_SPHERE element table, in the loader's list order, from bodies.json's `lists`."""
    entry = resolved[tag]
    by_line = {element["line"]: element for element in entry["elements"]}
    order = "reverse file order" if LISTS[tag]["link"]["at"] == "head" else "file order"
    count = len(entry["loader_order"])
    parts = [element_heading(name, tag, count, order)]
    inherit = resolved.get("inherit_type")
    if inherit is not None:
        leaves = inherit["copy_leaves"]
        kept = f'the list head (<code>{e(leaves[tag])}</code>)'
        if tag == "MASS":
            kept += f' or the total (<code>{e(leaves["mass_sum"])}</code>)'
        parts.append(f' These are the body\'s own lines only: <code>:INHERIT_TYPE</code> on '
                     f'{line_link(name, inherit["line"])} copies from {link(PREFIX, inherit["parent"])} but never '
                     f"writes {kept}.")
    parts.append("</p>")
    if count:
        stores = by_line[entry["loader_order"][0]]["stores"]
        header = "<tr><th>From the head</th><th>Line</th>" + "".join(
            offset_header(tag, stored["offset"], stored["field"]) for stored in stores) + "</tr>"
        rows = "".join(f"<tr><td>{position}</td><td>{line_link(name, line, str(line))}</td>"
                       + "".join(f"<td>{stored_html(tag, stored)}</td>" for stored in by_line[line]["stores"])
                       + "</tr>" for position, line in enumerate(entry["loader_order"], start=1))
        table = f'<div class="wide"><table>{header}{rows}</table></div>'
        if count > 1:
            table = (f"<details><summary>{count} <code>{e(tag)}</code> elements, from the head</summary>{table}"
                     "</details>")
        parts.append(table)
    if tag == "MASS":
        total = resolved["mass_sum"]
        terms = total["terms"]
        parts.append(f'<p><a href="#{e(list_anchor(tag))}"><code>+ {e(total["offset"])}</code></a> '
                     f'(<code>mass_sum</code>): <span class="num">{e(total["value"])}</span> '
                     f'(<code>{e(total["bits"])}</code>), the float32 running total of {terms} '
                     f"term{'' if terms == 1 else 's'}, each line's first number, added in file order.</p>")
    return "".join(parts)


def derived_html(stored):
    """A derived AEROFOIL word as bodies.json gives it: one value, each x87 precision's, a stored 0, or not
    established (no number)."""
    if stored.get("status") == AEROFOIL_NOT_ESTABLISHED:
        return f'<span class="label">not established</span>: {e(stored["reason"])}'
    if "stored" in stored:
        return f'<code>{e(stored["stored"])}</code>'
    if "by_precision" in stored:
        return "<br>".join(f'{e(precision)}-bit precision: <span class="num">{e(item["value"])}</span> '
                           f'(<code>{e(item["bits"])}</code>)' for precision, item in stored["by_precision"].items())
    return f'<span class="num">{e(stored["value"])}</span> (<code>{e(stored["bits"])}</code>)'


def position_header(tag, position, offsets):
    """The header of a :POSITION line's column: the line's number and the element offsets it is stored at."""
    return (f'<th>:POSITION {e(position)}<br><a href="#{e(list_anchor(tag))}"><code>+ {e(offsets[0])}</code> to '
            f"<code>+ {e(offsets[-1])}</code></a></th>")


def aerofoil_elements_html(name, lists):
    """Body `name`'s AEROFOIL element table, `loader_order` from the head: each element's source block and copy path,
    its kind_index and :POSITION lines as its source block's element stores them, and its derived words."""
    tag = BODY_AEROFOIL_ELEMENT["tag"]
    order = lists[name][tag]["loader_order"]
    parts = [element_heading(name, tag, len(order), "as the loader leaves it") + "</p>"]
    if not order:
        return "".join(parts)
    sources = {(record, element["line"]): element for record, entry in lists.items()
               for element in entry[tag]["elements"]}
    first = sources[(order[0]["record"], order[0]["line"])]["stores"]
    positions = sorted({stored["position"] for stored in first if "position" in stored and "copy_of" not in stored})
    copies = [stored for stored in first if "copy_of" in stored]
    derived = [stored["offset"] for stored in order[0]["derived"]]
    fields = {stored["offset"]: stored["field"] for stored in first}
    if copies:
        parts.append("<p>The handler also copies dwords within each element, not repeated in the table: "
                     + ", ".join(f'<code>+ {e(stored["offset"])}</code> holds <code>+ {e(stored["copy_of"])}</code>'
                                 for stored in copies) + ".</p>")
    header = ("<tr><th>From the head</th><th>Block</th>" + offset_header(tag, first[0]["offset"], first[0]["field"])
              + "".join(position_header(tag, position, [stored["offset"] for stored in first
                                                        if stored.get("position") == position and "copy_of" not in stored])
                        for position in positions)
              + "".join(offset_header(tag, offset, fields.get(offset)) for offset in derived) + "</tr>")
    rows = []
    for index, element in enumerate(order, start=1):
        source = element["record"]
        stores = sources[(source, element["line"])]["stores"]
        block = line_link(source, element["line"], f'{source} line {element["line"]}')
        if source != name:
            block += "<br>copied along " + " &rarr; ".join(e(item) for item in element["path"])
        kind = next(stored for stored in stores if "word" in stored)
        cells = [f"<td>{kind_html(tag, kind)}</td>"]
        for position in positions:
            held = [stored for stored in stores if stored.get("position") == position and "copy_of" not in stored]
            cells.append(f"<td>{line_link(source, held[0]['line'], str(held[0]['line']))}: "
                         + " ".join(f'<span class="num">{e(stored["written"])}</span>' if "written" in stored
                                    else f'<code>{e(stored["stored"])}</code>' for stored in held) + "</td>")
        cells += [f"<td>{derived_html(stored)}</td>" for stored in element["derived"]]
        rows.append(f"<tr><td>{index}</td><td>{block}</td>{''.join(cells)}</tr>")
    parts.append(f'<div class="wide"><table>{header}{"".join(rows)}</table></div>')
    return "".join(parts)


def origin_html(name, field, written):
    """Where one effective field comes from: the body's own line, a copied line along its path, or the zero fill."""
    if field["status"] == ZERO_FILLED:
        return "", "not declared along " + " &rarr; ".join(e(item) for item in field["path"]) + ": zero-filled"
    source, line = field["source"], field["source_line"]
    values = shown(field["values"], written, line)
    if "recomputed_by" in field:
        derived = ", ".join(f'<span class="num">{e(value)}</span> (<code>{e(bits)}</code>)'
                            for value, bits in zip(field["derived"], field["derived_bits"], strict=True))
        lines = ", ".join(line_link(source, item, str(item)) for item in field["derived_from"])
        values = (f'{derived}<br><span class="label">recomputed by <code>derive_body_dimensions</code></span> '
                  f"({routine_ref('dimensions')}) from <code>COLLISION_SPHERE</code> "
                  f"line{'s' if len(field['derived_from']) != 1 else ''} {lines or 'none'} of {e(source)}; "
                  f"declared {values}")
    path = " &rarr; ".join(e(item) for item in field["path"])
    if field["status"] == "declared":
        where = f"own {line_link(name, line)}"
    else:
        where = f"copied from {line_link(source, line, f'{source} line {line}')} along {path}"
    return values, where


def effective_html(name, entry, written):
    """An inheriting body's "Effective fields" table, body-<name>-effective, with what the copy overwrote or kept."""
    kinds = body_copy_kinds()
    rows = []
    for tag in body_tags():
        field = entry["fields"][tag]
        values, where = origin_html(name, field, written)
        offsets = "<br>".join(f"<code>+ {e(offset)}</code>" for offset in field["offsets"])
        rows.append(f'<tr><td><a href="#{e(store_anchor(tag))}"><code>{e(tag)}</code></a></td><td>{offsets}</td>'
                    f'<td>{e(COPY_TEXT[kinds[tag]])}</td><td>{e(field["status"])}</td><td>{values}</td>'
                    f"<td>{where}</td></tr>")
    parts = [f'<h3 id="{e(effective_anchor(name))}">Effective fields</h3>'
             f'<p>What the loader leaves in each field once the whole record is read: its own declaration, the value '
             f'<code>:INHERIT_TYPE</code> on {line_link(name, entry["inherit_type"]["line"])} copied from '
             f'{link(PREFIX, entry["inherit_type"]["parent"])} (traced to the line that declares it), or the zero fill. '
             "Values are shown as written on that line.</p>"
             '<div class="wide"><table><tr><th>Field</th><th>Offsets</th><th>Copy</th><th>Status</th><th>Value</th>'
             f'<th>From</th></tr>{"".join(rows)}</table></div>']
    for key, text in (("overwritten", "Declarations the copy overwrote"),
                      ("kept", "Declarations the copy kept (the body's own name was not empty)")):
        if entry[key]:
            items = ", ".join(f'<code>{e(item["tag"])}</code> on {line_link(name, item["line"])}' for item in entry[key])
            parts.append(f"<p>{text}: {items}.</p>")
    if entry["warnings"]:
        items = ", ".join(f'<code>{e(item["tag"])}</code> (declared {e(item["current"])} on '
                          f'{line_link(name, item["current_line"])}, parent\'s {e(item["new"])})'
                          for item in entry["warnings"])
        parts.append(f'<p>The copy calls its "Possibly overwriting" warning for {items}.</p>')
    return "".join(parts)


def render(database, pe, revision, entrance=False, users=None, written=None):
    """Return the page. build() must have accepted the inputs first.

    users, when given, is check_car_users()'s {body: [(car, tag, basis)]}: each body section then gets a "Used by
    cars" block. Without it the page has none and does not mention the cars. written, when given, is
    written_tokens()'s {line: [source tokens]} from the verified BODYDATA.DAT.
    """
    records = database["records"]
    effective = database["effective_fields"]
    parts = [page_start("Ford Racing 3 demo body dossier", PAGE, STYLE + EXTRA_STYLE + WIDE_STYLE, entrance),
             "<h1>Ford Racing 3 demo: body dossier</h1><dl>",
             f'<dt>Executable</dt><dd><code>{e(pe.get("file", "fr3.exe"))}</code> SHA-256 <code>{e(pe["sha256"])}</code>, '
             f'PE timestamp {e(pe.get("timestamp_header_utc", "unknown"))}</dd>',
             f'<dt>Body database</dt><dd><code>{e(database["source"])}</code> '
             f'SHA-256 <code>{e(database["sha256"])}</code></dd>',
             f"<dt>Producer revision</dt><dd><code>{e(revision)}</code> (<code>scripts/body_dossier.py</code>)</dd>",
             f"<dt>Records</dt><dd>{len(records)}</dd>",
             f'<dt>Loaded by</dt><dd>{routine_ref("load")}; record copy {routine_ref("copy")}; lookup '
             f'{routine_ref("lookup")}; <code>DIMENSIONS</code> helper {routine_ref("dimensions")}; their disassembly '
             "on the routines page. These are exported disassembly files, not annotated routines; their labels are "
             "analyst-assigned, not original symbols.</dd></dl>",
             f'<p class="scope">{SCOPE}</p>']
    if users is not None:
        parts.append(used_by_scope(DATABASE, "body"))
    parts += [store_section(), list_section(), inherit_section(database)]
    parts.append('<h2 id="summary">Summary</h2><div class="wide"><table><tr><th>Record</th><th>Line</th><th>Parent</th>'
                 + "".join(f"<th><code>{e(tag)}</code></th>" for tag in LISTS) + "</tr>")
    for record in records:
        inherit = record["fields"].get("INHERIT_TYPE")
        counts = [len(record["repeated"][tag]) for tag in COLLAPSED] + [len(record["aerofoils"])]
        parts.append(f'<tr><td>{link(PREFIX, record["type"])}</td><td>{e(record["line"])}</td>'
                     f'<td>{link(PREFIX, inherit["values"][0]) if inherit else ""}</td>'
                     + "".join(f"<td>{count}</td>" for count in counts) + "</tr>")
    parts.append("</table></div>")
    for record in records:
        name = record["type"]
        inherit = record["fields"].get("INHERIT_TYPE")
        parts.append(f'<section class="record" id="{e(anchor(PREFIX, name))}"><h2>{e(name)}</h2>'
                     f'<p>Declared at line {e(record["line"])} of <code>{e(database["source"])}</code>'
                     + (f'; inherits from {link(PREFIX, inherit["values"][0])} on {line_link(name, inherit["line"])}'
                        if inherit else "") + ".</p>")
        if users is not None:
            parts.append(f'<div class="wide">{used_by_section(PREFIX, name, users.get(name, []), DATABASE)}</div>')
        parts.append(f'<h3>Declarations, as written</h3>{declarations_html(record, written)}')
        parts.append(lists_html(record, database["lists"]))
        if inherit:
            parts.append(effective_html(name, effective[name], written))
        parts.append("</section>")
    parts.append("</body></html>\n")
    return "\n".join(parts)


def build(bodies_path, pe_path, output, revision=None, entrance=False, evidence_path=EVIDENCE, selected=SELECTED,
          car_usage=None, game_dir=None, tags_path=TAGS):
    """Read and check every input, then write the page to `output`; return the number of bodies.

    evidence_path is the field-evidence.json whose sites the routines page beside the page anchors, and selected the
    directory of disassembly files it gives a section each. entrance=True adds the entrance page to the nav bar, for
    scripts/build_research.py. car_usage, when given, is text_database.car_usage() of the cars' references: each body
    section then lists the cars that name it, linked to cars.html, which must be beside the page. game_dir, when given,
    is the extracted game directory holding BODYDATA.DAT, verified against bodies.json (parsed with the tag registry
    at tags_path) so exact written tokens are rendered.
    """
    database = load_json(bodies_path, "Body database (run scripts/text_database.py first)")
    pe = load_json(pe_path, "PE metadata")
    check_pe(pe)
    check_records(database)
    check_derived(database)
    written = None
    if game_dir is not None:
        source = Path(game_dir) / database["source"]
        require(source.is_file(), f"{database['source']} not found under {game_dir} "
                                  "(run scripts/acquire_demo.py inputs --legacy-demo)")
        written = written_tokens(database, source.read_bytes(), load_known_tags(tags_path))
    check_sites(load_json(evidence_path, "Field evidence (analysis/selected/field-evidence.json)"))
    require(Path(selected).is_dir(), f"Disassembly directory not found: {selected}")
    check_routine_files(routine_index.disassembly_files(selected))
    users = None if car_usage is None else check_car_users(car_usage, DATABASE, database["records"])
    page = render(database, pe, revision or producer_revision(), entrance, users, written=written)
    Path(output).parent.mkdir(parents=True, exist_ok=True)
    Path(output).write_text(page, encoding="utf-8")
    return len(database["records"])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--bodies", type=Path, default=DEFAULT_INPUT,
                        help="bodies.json written by scripts/text_database.py (default: %(default)s)")
    parser.add_argument("--game", type=Path, default=DEFAULT_GAME,
                        help="Extracted Program_Executable_Files directory holding BODYDATA.DAT, to show exact written "
                             "tokens (default: %(default)s)")
    parser.add_argument("--pe", type=Path, default=REPO_ROOT / "analysis/pe-metadata.json",
                        help="fr3.exe identity (default: %(default)s)")
    parser.add_argument("--evidence", type=Path, default=EVIDENCE,
                        help="Byte-checked sites the page links to on routines.html (default: %(default)s)")
    parser.add_argument("--selected", type=Path, default=SELECTED,
                        help="Disassembly files the routines page gives a section each (default: %(default)s)")
    parser.add_argument("--tags", type=Path, default=TAGS, help="Tag registry (default: %(default)s)")
    parser.add_argument("--output", type=Path, default=REPO_ROOT / "artifacts/dossier" / PAGE,
                        help="Page to write, next to cars.html and routines.html; keep it out of Git, it holds game "
                             "data (default: %(default)s)")
    args = parser.parse_args()
    try:
        count = build(args.bodies, args.pe, args.output, evidence_path=args.evidence, selected=args.selected,
                      game_dir=args.game, tags_path=args.tags)
    except (ValueError, KeyError, TypeError, AttributeError, OSError) as error:
        raise SystemExit(f"body_dossier.py: {error}") from None
    print(f"Wrote {count} bodies to {args.output}")


if __name__ == "__main__":
    main()
