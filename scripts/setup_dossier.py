"""Generate the offline "Setups" research page, setups.html.

Inputs, all produced elsewhere and only read here:
  * setups.json from scripts/text_database.py: `records`, plus the CARSETUP.DAT path and SHA-256. Each declaration
    keeps the value tokens exactly as written (`written`), beside the parsed `values`; the page shows those tokens.
    Only the records are read: the derived replays (`handler_values`, `effective_fields`, `aerofoil_angles`) are not
    shown, so build_research.py writes setups.json bare.
  * CARSETUP.DAT itself under the extracted game directory (when passed via `--game` / `game_dir`, as the CLI default
    and scripts/build_research.py do), verified against setups.json's SHA-256, with every declared line's tokens
    checked against the file, so the tokens shown are the file's.
  * analysis/selected/field-evidence.json: the byte-checked sites the page links to on the routines page.
  * analysis/selected/*.asm: the disassembly files the routines page (scripts/routine_index.py) gives a section each,
    asm-<file stem>. The setup loader, record copy and lookup are exported there (load_setup_database.asm,
    copy_setup_record.asm, find_setup_record.asm) but are not annotated routines in analysis/annotated/status.json,
    so the page links those file sections rather than routine sections.
  * analysis/pe-metadata.json: the executable's identity.

The page is a static HTML file with inline CSS, no JavaScript and no external resources other than the rights-holder
notice's two links. It has:
  * a "Loaded by" line linking the setup loader, record copy and lookup to their file sections on routines.html;
  * a "Where each field is stored" section with two tables, each row with the id setup-store-<TAG>. The first has one
    row per tag in SETUP_FIELD_STORES, in payload offset order: the payload offsets it writes, their width and
    Fr3SetupRecord field (analyst labels), its dispatch site (the `cmp eax, <id>` and the selecting jg after a range
    compare, or, for a tag no compare names, the two compares it is selected between), and per offset the float reader
    call and the fstp that stores it, each linked to routines.html#site-<va>. The second has one row per
    SETUP_MAPPED_HANDLERS tag (GEARING_ARRAY, MASS, AEROFOIL_ANGLES, SUSPENSION_NATURAL_LENGTH), in the order of the
    lowest record offset it writes: its dispatch site, its handler span (first to last instruction), its reader calls
    and every record offset it writes, with width, field and store site. The paragraph above them gives the
    INHERIT_TYPE path and copy (SETUP_COPY), which are byte-checked, and says, from the data, how many setups declare
    :INHERIT_TYPE;
  * a summary table and one section per setup, setup-<name>, with its declarations exactly as written, in line
    order, each row with the id setup-<name>-line-<n>: every tag line, each GEARING_ARRAY row on its own line, and the
    untagged lines, kept verbatim and not applied. A setup's :INHERIT_TYPE is labelled unresolved, as a brake's is:
    no parent value is copied into a child here.

Given the cars' reverse index (text_database.car_usage(), as scripts/build_research.py passes it), each setup section
also gets a "Used by cars" block, setup-<name>-used-by: the cars whose CAR_SETUP_TYPE names the setup, in CARDATA.DAT
order, each linked to cars.html#car-<name> and cars.html#car-store-CAR_SETUP_TYPE with the reference's basis. Without
it, as from the command line, the page has no such block.

Values are shown as declared: no units, physics, gear, angle or menu meaning are claimed.

The script refuses to write the page, and exits non-zero, when an input is missing or malformed: `records` that are
not a list, a record without `type`, `line` or `fields`, a field whose `written` tokens do not parse to its `values`,
duplicate setup names, an :INHERIT_TYPE that does not name an earlier setup, a linked site missing from
field-evidence.json, PE metadata without `sha256`, usage naming a setup the database lacks, a CARSETUP.DAT that does
not match setups.json, two ids on the page that coincide, or a setup routine whose disassembly file (and so its
asm-<stem> section on the routines page) is missing or does not start at its entry VA.
"""
import argparse
from collections import Counter
import hashlib
from pathlib import Path
import re

from dossier_common import (ROUTINES_PAGE, STYLE, anchor, check_car_users, check_fields, check_pe, e, line_anchor, link, load_json,
                            page_start, producer_revision, site_link, used_by_scope, used_by_section)
from record_dossier import EXTRA_STYLE, INHERIT_NOTE, UNTAGGED_NOTE, sites_html
import routine_index
from text_database import (FLOAT_READER, REPO_ROOT, SETUP_COPIED_ONLY, SETUP_COPY, SETUP_DISPATCH_ONLY,
                           SETUP_FIELD_STORES, SETUP_LOADER_SPAN, SETUP_LOOKUP, SETUP_MAPPED_HANDLERS,
                           NAME, SETUP_RECORD_SIZE, TextDatabaseError, WORD, lines_of, number, require, setup_value_counts,
                           setup_values)

PAGE = "setups.html"
PREFIX = "setup"
DATABASE = "setups"
SOURCE_FILE = "CARSETUP.DAT"
DEFAULT_INPUT = REPO_ROOT / "artifacts/text-databases/setups.json"
DEFAULT_GAME = REPO_ROOT / "inputs/extracted/Program_Executable_Files"
EVIDENCE = REPO_ROOT / "analysis/selected/field-evidence.json"
SELECTED = REPO_ROOT / "analysis/selected"
# The setup routines the page links, by role: the disassembly file whose section on the routines page it links, and
# the entry VA that file's export span must start at.
ROUTINE_FILES = {"load": ("load_setup_database.asm", SETUP_LOADER_SPAN[0]),
                 "copy": ("copy_setup_record.asm", SETUP_COPY["span"][0]),
                 "lookup": ("find_setup_record.asm", int(SETUP_LOOKUP["routine"], 16))}
# The reader calls a mapped handler's steps name, as the page shows them.
READER_CALLS = {"call integer": "integer reader", "call float": "float reader", "call enum": "enum reader"}
# The ids the page writes whatever its data; record anchors cannot take them, since setup names hold no "-".
FIXED_IDS = ("field-stores", "summary")
# Like the brake page: the store tables scroll on their own and long hashes wrap, so a phone-width page does not
# scroll sideways.
WIDE_STYLE = ".wide { overflow-x: auto; }\ndd code { overflow-wrap: anywhere; }\n"
SCOPE = ("Scope: values are shown exactly as written in <code>CARSETUP.DAT</code>, in line order, commas included. "
         "The meaning, units and physics of the values are not established, and nothing is computed from them: no "
         "<code>GEARING_ARRAY</code> row is read as a gear, no <code>MASS</code> value as a mass and no "
         "<code>AEROFOIL_ANGLES</code> value as an angle. Setup inheritance (<code>:INHERIT_TYPE</code>) is not "
         "resolved here: a setup that declares it is labelled unresolved and no parent value is copied into it.")
ID_PATTERN = re.compile(r' id="([^"]*)"')


def store_anchor(tag):
    """The id of setup tag `tag`'s row in the "Where each field is stored" tables."""
    return anchor(PREFIX, "store", tag)


def setup_tags():
    """The tags in SETUP_FIELD_STORES, in payload order of their lowest offset (+0x18 to +0x10c)."""
    return sorted(SETUP_FIELD_STORES,
                  key=lambda tag: min(int(offset, 16) for offset in SETUP_FIELD_STORES[tag]["offsets"]))


def handler_writes(tag):
    """A SETUP_MAPPED_HANDLERS tag's record writes as (store site, write), in record offset order."""
    writes = SETUP_MAPPED_HANDLERS[tag]["record_writes"]
    return sorted(writes.items(), key=lambda item: (int(item[1]["offset"], 16), int(item[0], 16)))


def handler_tags():
    """The SETUP_MAPPED_HANDLERS tags, in order of the lowest record offset each writes."""
    return sorted(SETUP_MAPPED_HANDLERS, key=lambda tag: int(handler_writes(tag)[0][1]["offset"], 16))


def handler_span(tag):
    """The first and last instruction of a mapped handler's steps, as VAs."""
    steps = SETUP_MAPPED_HANDLERS[tag]["steps"]
    return int(steps[0][0], 16), int(steps[-1][0], 16)


def handler_reads(tag):
    """A mapped handler's reader calls, in order, as (VA, reader)."""
    return [(int(va, 16), READER_CALLS[text]) for va, _, text in SETUP_MAPPED_HANDLERS[tag]["steps"]
            if text in READER_CALLS]


def copy_site_vas():
    """The INHERIT_TYPE path's sites the page links: the compare, the parent name read, the lookup call, the copy
    call and the copy's body lookup call."""
    return [SETUP_COPY["compare"], SETUP_COPY["read_name"]["call"], SETUP_COPY["find_parent"]["call"],
            SETUP_COPY["call"], SETUP_COPY["tail"]["call"]]


def dispatch_vas(entry):
    """The dispatch sites a stored or mapped tag's row links: its compare and selecting jg, or the two compares and
    jumps it is selected between."""
    vas = [entry[key] for key in ("compare", "after_range") if key in entry]
    for side in entry.get("between", {}).values():
        vas.extend((side["compare"], side["jump"]))
    return vas


def site_vas():
    """Every byte-checked site the page links: each stored tag's dispatch sites, reader calls and stores, each mapped
    handler's dispatch sites, span, reader calls and record writes, and the INHERIT_TYPE path's sites."""
    vas = {int(va, 16) for va in copy_site_vas()}
    for entry in SETUP_FIELD_STORES.values():
        vas |= {int(va, 16) for va in dispatch_vas(entry)}
        vas |= {int(va, 16) for store in entry["offsets"].values() for va in (store["read"], *store["sites"])}
    for tag, entry in SETUP_MAPPED_HANDLERS.items():
        vas |= {int(va, 16) for va in dispatch_vas(entry)}
        vas |= set(handler_span(tag)) | {va for va, _ in handler_reads(tag)}
        vas |= {int(va, 16) for va in entry["record_writes"]}
    return vas


def check_sites(evidence):
    """Refuse a linked setup site that field-evidence.json, which the routines page anchors, lacks."""
    require(isinstance(evidence, list) and all(isinstance(site, dict) and isinstance(site.get("va"), int)
                                               for site in evidence), "field-evidence.json must be a list of sites")
    missing = sorted(site_vas() - {site["va"] for site in evidence})
    require(not missing, "These linked setup sites are not in field-evidence.json: "
                         + ", ".join(f"0x{va:08x}" for va in missing))


def check_routine_files(files):
    """Refuse a setup routine whose disassembly file is missing or starts elsewhere; return {role: file name}.

    files is routine_index.disassembly_files() of the directory the routines page indexes: it gives every one of them
    a section, asm-<file stem>, which the page links.
    """
    spans = {item["name"]: item["start"] for item in files}
    found = {}
    for role, (name, va) in ROUTINE_FILES.items():
        require(name in spans, f"The routines page has no section {routine_index.file_anchor(name)}: {name}, the setup "
                               f"{role} routine this page links to, is not among the disassembly files")
        require(spans[name] == va, f"{name}, the setup {role} routine this page links to, starts at "
                                   f"0x{spans[name]:08x}, not 0x{va:08x}")
        found[role] = name
    return found


def tag_entry(tag):
    """The loader's entry for a dispatched setup tag, or None for a tag the setup loader does not dispatch."""
    for entries in (SETUP_FIELD_STORES, SETUP_MAPPED_HANDLERS, SETUP_DISPATCH_ONLY):
        if tag in entries:
            return entries[tag]
    return None


def check_written(field, tag, where):
    """Refuse a declaration whose `written` tokens do not parse, as parse_setups() reads them, to its `values`."""
    require(isinstance(field.get("written"), list) and all(isinstance(token, str) for token in field["written"]),
            f"{where}.written must be a list of strings")
    entry = tag_entry(tag)
    require(entry is not None, f"{where}: :{tag} is not a tag the setup loader dispatches")
    words, count = setup_value_counts(entry)
    try:
        parts = setup_values(field["written"], field["line"], tag)
        parsed = parts[:words] + [number(part, field["line"]) for part in parts[words:]]
    except TextDatabaseError as error:
        raise ValueError(f"{where}: {error}") from None
    require(len(parts) == words + count and all(WORD.match(part) for part in parts[:words]),
            f"{where}: :{tag} needs {words} word{'s' if words != 1 else ''} and {count} number"
            f"{'s' if count != 1 else ''}, as the setup loader reads them")
    require(len(parsed) == len(field["values"])
            and all(type(a) is type(b) and a == b for a, b in zip(parsed, field["values"], strict=False)),
            f"{where}: written {' '.join(field['written'])!r} does not parse to the values setups.json holds "
            f"{field['values']!r} (rerun scripts/text_database.py)")


def check_rows(field, where):
    """Refuse GEARING_ARRAY rows that are not as parse_setups() keeps them: as many as the line's count, each an
    integer and a number written on its own line."""
    rows = field.get("rows")
    require(isinstance(rows, list), f"{where}.rows must be a list")
    require(len(rows) == field["values"][0], f"{where} has {len(rows)} rows, its count says {field['values'][0]}")
    for k, row in enumerate(rows):
        label = f"{where}.rows[{k}]"
        check_fields(row, {"line": int, "values": list, "written": list}, label)
        require(all(isinstance(token, str) for token in row["written"]), f"{label}.written must be a list of strings")
        try:
            parts = setup_values(row["written"], row["line"], "GEARING_ARRAY")
            parsed = [number(part, row["line"]) for part in parts]
        except TextDatabaseError as error:
            raise ValueError(f"{label}: {error}") from None
        require(len(parsed) == 2 and isinstance(parsed[0], int)
                and all(type(a) is type(b) and a == b for a, b in zip(parsed, row["values"], strict=False))
                and len(row["values"]) == 2,
                f"{label}: written {' '.join(row['written'])!r} is not the integer and number setups.json holds "
                f"{row['values']!r} (rerun scripts/text_database.py)")


def check_records(database, label="setups.json"):
    """Check setups.json's shape, written tokens and INHERIT_TYPE references; refuse anything parse_setups() would
    not have written."""
    check_fields(database, {"source": str, "sha256": str, "records": list}, label)
    require(database["records"], f"{label} has no records")
    names = set()
    for i, record in enumerate(database["records"]):
        where = f"{label}.records[{i}]"
        check_fields(record, {"type": str, "line": int, "fields": dict}, where)
        name = record["type"]
        require(name not in names, f"{label} has duplicate record name {name!r}")
        require(NAME.match(name), f"{where}.type {name!r} is not a record name")
        lines = [record["line"]]
        for tag, field in record["fields"].items():
            field_label = f"{where}.fields.{tag}"
            check_fields(field, {"line": int, "values": list}, field_label)
            lines.append(field["line"])
            if tag == "INHERIT_TYPE":
                require(len(field["values"]) == 1 and isinstance(field["values"][0], str),
                        f"{field_label}.values must name one parent")
                parent = field["values"][0]
                require(parent in names, f"{label}: {name!r} inherits {parent!r}, which is not an earlier record")
                continue
            check_written(field, tag, field_label)
            if "block" in tag_entry(tag):
                check_rows(field, field_label)
                lines.extend(row["line"] for row in field["rows"])
            else:
                require("rows" not in field, f"{field_label} has rows, but :{tag} opens no block")
        require(isinstance(record.get("untagged", []), list), f"{where}.untagged must be a list")
        for j, item in enumerate(record.get("untagged", [])):
            check_fields(item, {"line": int, "tokens": list}, f"{where}.untagged[{j}]")
            require(item["tokens"] and all(isinstance(token, str) for token in item["tokens"]),
                    f"{where}.untagged[{j}].tokens must be a non-empty list of strings")
            lines.append(item["line"])
        repeated = sorted(line for line, count in Counter(lines).items() if count > 1)
        require(not repeated, f"{where} declares more than one thing on line " + ", ".join(map(str, repeated)))
        names.add(name)


def check_source(database, data):
    """Check `data` against setups.json's SHA-256 and every declared line's tokens against the file.

    Refuses a hash mismatch, or a tag line, GEARING_ARRAY row or untagged line whose tokens are not the ones
    setups.json keeps, so the tokens the page shows are the file's own.
    """
    require(hashlib.sha256(data).hexdigest() == database["sha256"],
            f"{database['source']} does not match setups.json's SHA-256 (rerun scripts/text_database.py)")
    lines = dict(lines_of(data))
    for record in database["records"]:
        where = f"setup {record['type']!r}"
        expected = [(record["line"], [":CAR_TYPE", record["type"]])]
        for tag, field in record["fields"].items():
            expected.append((field["line"], [f":{tag}", *field.get("written", field["values"])]))
            expected.extend((row["line"], row["written"]) for row in field.get("rows", []))
        expected.extend((item["line"], item["tokens"]) for item in record.get("untagged", []))
        for line, tokens in expected:
            require(lines.get(line) == tokens,
                    f"{where}: line {line} of {database['source']} is not {' '.join(tokens)!r} "
                    "(rerun scripts/text_database.py)")


def file_link(name):
    """A link to a disassembly file's section on the routines page, showing its label."""
    stem = Path(name).stem
    return f'<a href="{e(ROUTINES_PAGE)}#{e(routine_index.file_anchor(name))}"><code>{e(stem)}</code></a>'


def routine_ref(role):
    name, va = ROUTINE_FILES[role]
    return f"{file_link(name)} (<code>0x{va:08x}</code>)"


def inheriting(records):
    return [record for record in records if "INHERIT_TYPE" in record["fields"]]


def inherit_summary(records):
    """What the data says about inheritance: no setup declares :INHERIT_TYPE, or which ones do, unresolved."""
    found = inheriting(records)
    if not found:
        return (f"No setup in <code>{SOURCE_FILE}</code> declares <code>:INHERIT_TYPE</code>, so no setup's values "
                "depend on the copy.")
    names = ", ".join(link(PREFIX, record["type"]) for record in found)
    return (f'<span class="label">unresolved</span>: {len(found)} setup{"" if len(found) == 1 else "s"} in '
            f"<code>{SOURCE_FILE}</code> declare{'s' if len(found) == 1 else ''} <code>:INHERIT_TYPE</code> "
            f"({names}). Which of the parent's values each ends up with is not resolved here, so only its own "
            "declarations are shown.")


def dispatch_html(entry):
    """How the compare tree selects a tag's handler, each site linked."""
    if "between" in entry:
        above, below = entry["between"]["above"], entry["between"]["below"]
        return (f'no compare names <code>0x{entry["id"]:x}</code>: the <code>jge</code> after '
                f'<code>cmp eax, 0x{entry["id"] + 1:x}</code> {site_link(int(below["compare"], 16))} not jumping '
                f'({site_link(int(below["jump"], 16))}), then the <code>jg</code> after '
                f'<code>cmp eax, 0x{entry["id"] - 1:x}</code> {site_link(int(above["compare"], 16))} jumping '
                f'({site_link(int(above["jump"], 16))})')
    text = f'<code>cmp eax, 0x{entry["id"]:x}</code> {site_link(int(entry["compare"], 16))}'
    if "after_range" in entry:
        text += f', then <code>jg</code> {site_link(int(entry["after_range"], 16))}'
    return text


def offsets_html(entry, key):
    """One line per payload offset a tag writes, by `key`: the offset itself, its width or its field."""
    lines = []
    for offset, store in entry["offsets"].items():
        if key == "offset":
            lines.append(f"<code>+ {e(offset)}</code>")
        elif key == "field":
            lines.append(f"<code>{e(store['field'])}</code>")
        else:
            lines.append(e(store[key]))
    return "<br>".join(lines)


def stored_table():
    """One row per SETUP_FIELD_STORES tag, in payload offset order."""
    rows = []
    for tag in setup_tags():
        entry = SETUP_FIELD_STORES[tag]
        reads = "<br>".join(f"<code>+ {e(offset)}</code>: {site_link(int(store['read'], 16))}"
                            for offset, store in entry["offsets"].items())
        stores = "<br>".join(f"<code>+ {e(offset)}</code>: {sites_html(store['sites'])}"
                             for offset, store in entry["offsets"].items())
        rows.append(f'<tr id="{e(store_anchor(tag))}"><td><code>{e(tag)}</code></td>'
                    f'<td>{offsets_html(entry, "offset")}</td><td>{offsets_html(entry, "width")}</td>'
                    f'<td>{offsets_html(entry, "field")}</td><td>{dispatch_html(entry)}</td><td>{reads}</td>'
                    f"<td>{stores}</td></tr>")
    return ('<div class="wide"><table><tr><th>Tag</th><th>Offsets</th><th>Width</th><th>Field</th><th>Dispatch</th>'
            f'<th>Read</th><th>Store</th></tr>{"".join(rows)}</table></div>')


def mapped_table():
    """One row per SETUP_MAPPED_HANDLERS tag: its dispatch, handler span, reader calls and record writes."""
    rows = []
    for tag in handler_tags():
        entry = SETUP_MAPPED_HANDLERS[tag]
        first, last = handler_span(tag)
        reads = "<br>".join(f"{e(reader)}: {site_link(va)}" for va, reader in handler_reads(tag))
        writes = "<br>".join(
            f'<code>+ {e(write["offset"])}{" + " + e(write["index"]) if write.get("index") else ""}</code> '
            f'{e(write["width"])} <code>{e(write["field"])}</code>: {site_link(int(site, 16))}'
            for site, write in handler_writes(tag))
        rows.append(f'<tr id="{e(store_anchor(tag))}"><td><code>{e(tag)}</code></td><td>{dispatch_html(entry)}</td>'
                    f"<td>{site_link(first)} to {site_link(last)}</td><td>{reads}</td><td>{writes}</td></tr>")
    return ('<div class="wide"><table><tr><th>Tag</th><th>Dispatch</th><th>Handler (first to last instruction)</th>'
            f'<th>Reader calls</th><th>Record writes (offset, width, field: store)</th></tr>{"".join(rows)}'
            "</table></div>")


def store_section(records):
    """Where the setup loader stores each tag, linked to its byte-checked sites, and the INHERIT_TYPE path."""
    copied_only = ", ".join(f"<code>+ {e(offset)}</code>" for offset in SETUP_COPIED_ONLY)
    return ('<h2 id="field-stores">Where each field is stored</h2>'
            f'<p>The loader {routine_ref("load")} stores each tag into the <code>0x{SETUP_RECORD_SIZE:x}</code>-byte '
            "record as it parses it. The tags in the first table are stored directly: each value is read with the "
            f"float reader at <code>0x{FLOAT_READER:08x}</code> and stored with <code>fstp</code>, one call per "
            "payload offset, so a tag with two offsets reads two values, stored first then second. Each row gives the "
            "payload offsets, their width and <code>Fr3SetupRecord</code> field (an analyst label for the tag's first "
            "or second value), the dispatch that selects the handler, and the reader call and the store for each "
            "offset, each linked to its byte-checked site on the routines page. Where the compare is a range compare, "
            "the handler is selected by the <code>jg</code> after its <code>jge</code> not jumping; three tags have no "
            "compare of their own and are selected between the compares of their neighbouring IDs.</p>"
            f"{stored_table()}"
            "<p>The tags in the second table have handlers that do more than store each value they read. Each row "
            "gives the dispatch, the handler's first and last instruction, its reader calls and every record offset "
            "it writes, with its width, its <code>Fr3SetupRecord</code> field (analyst labels) and the store, each "
            "linked to its byte-checked site. <code>GEARING_ARRAY</code> stores its count's low byte and then each "
            "row's number at the slot its row's integer selects (<code>+ 0x1c + ecx*4</code>). What the "
            "<code>SUSPENSION_NATURAL_LENGTH</code>, <code>MASS</code> and <code>AEROFOIL_ANGLES</code> handlers "
            "compute from the values is not shown here.</p>"
            f"{mapped_table()}"
            f'<p><code>:INHERIT_TYPE</code> (<code>cmp eax, 0x{SETUP_COPY["id"]:x}</code> '
            f'{site_link(int(SETUP_COPY["compare"], 16))}) reads the parent\'s name '
            f'({site_link(int(SETUP_COPY["read_name"]["call"], 16))}), looks it up with {routine_ref("lookup")} '
            f'({site_link(int(SETUP_COPY["find_parent"]["call"], 16))}) and calls the record copy '
            f'{routine_ref("copy")} ({site_link(int(SETUP_COPY["call"], 16))}), which copies '
            "<code>+ 0x14</code> and <code>+ 0x18</code> to <code>+ 0x12f</code> from the parent: every offset in "
            f"both tables, plus {copied_only}, which no tag writes. It stores no parent address. After the copy it "
            f'calls the body lookup with the record ({site_link(int(SETUP_COPY["tail"]["call"], 16))}). That path '
            f"and copy are byte-checked. {inherit_summary(records)}</p>")


def declaration_rows(record):
    """Every line the setup declares, as (line, tag cell, values cell), in line order."""
    items = []
    for tag, field in record["fields"].items():
        if tag == "INHERIT_TYPE":
            items.append((field["line"], f"<code>:{e(tag)}</code>",
                          "parent " + link(PREFIX, field["values"][0]) + INHERIT_NOTE))
            continue
        shown = f'<span class="num">{e(" ".join(field["written"]))}</span>'
        if "rows" in field:
            count = len(field["rows"])
            shown += f" ({count} row{'' if count == 1 else 's'} follow{'s' if count == 1 else ''})"
        items.append((field["line"], f"<code>:{e(tag)}</code>", shown))
        for k, row in enumerate(field.get("rows", []), 1):
            items.append((row["line"], f"(<code>:{e(tag)}</code> row {k})",
                          f'<span class="num">{e(" ".join(row["written"]))}</span>'))
    for item in record.get("untagged", []):
        items.append((item["line"], "(untagged)", f'<code>{e(" ".join(item["tokens"]))}</code>'
                                                 + UNTAGGED_NOTE.format("")))
    return sorted(items, key=lambda item: item[0])


def declarations(record):
    body = "".join(f'<tr id="{e(line_anchor(PREFIX, record["type"], line))}"><td>{e(line)}</td><td>{tag}</td>'
                   f"<td>{shown}</td></tr>" for line, tag, shown in declaration_rows(record))
    return f"<table><tr><th>Line</th><th>Tag</th><th>Values, as written</th></tr>{body}</table>"


def render(database, pe, revision, entrance=False, users=None):
    """Return the page. build() must have accepted the inputs first.

    users, when given, is check_car_users()'s {setup: [(car, tag, basis)]}: each setup section then gets a "Used by
    cars" block. Without it the page has none and does not mention the cars.
    """
    records = database["records"]
    inherits = bool(inheriting(records))
    parts = [page_start("Ford Racing 3 demo setup dossier", PAGE, STYLE + EXTRA_STYLE + WIDE_STYLE, entrance),
             "<h1>Ford Racing 3 demo: setup dossier</h1><dl>",
             f'<dt>Executable</dt><dd><code>{e(pe.get("file", "fr3.exe"))}</code> SHA-256 <code>{e(pe["sha256"])}</code>, '
             f'PE timestamp {e(pe.get("timestamp_header_utc", "unknown"))}</dd>',
             f'<dt>Setup database</dt><dd><code>{e(database["source"])}</code> '
             f'SHA-256 <code>{e(database["sha256"])}</code></dd>',
             f"<dt>Producer revision</dt><dd><code>{e(revision)}</code> (<code>scripts/setup_dossier.py</code>)</dd>",
             f"<dt>Records</dt><dd>{len(records)}</dd>",
             f'<dt>Loaded by</dt><dd>{routine_ref("load")}; record copy {routine_ref("copy")}; lookup '
             f'{routine_ref("lookup")}; their disassembly on the routines page. These are exported disassembly '
             "files, not annotated routines; their labels are analyst-assigned, not original symbols.</dd></dl>",
             f'<p class="scope">{SCOPE}</p>']
    if users is not None:
        parts.append(used_by_scope(DATABASE, "setup"))
    parts.append(store_section(records))
    parts.append('<h2 id="summary">Summary</h2><table><tr><th>Record</th><th>Line</th>'
                 + ("<th>Parent (unresolved)</th>" if inherits else "") + "</tr>")
    for record in records:
        row = f'<tr><td>{link(PREFIX, record["type"])}</td><td>{e(record["line"])}</td>'
        if inherits:
            inherit = record["fields"].get("INHERIT_TYPE")
            row += f'<td>{link(PREFIX, inherit["values"][0]) if inherit else ""}</td>'
        parts.append(row + "</tr>")
    parts.append("</table>")
    for record in records:
        name = record["type"]
        parts.append(f'<section class="record" id="{e(anchor(PREFIX, name))}"><h2>{e(name)}</h2>'
                     f'<p>Declared at line {e(record["line"])} of <code>{e(database["source"])}</code>.</p>')
        if users is not None:
            parts.append(used_by_section(PREFIX, name, users.get(name, []), DATABASE))
        inherit = record["fields"].get("INHERIT_TYPE")
        if inherit:
            parts.append(f'<div class="unresolved"><p><span class="label">unresolved</span>: <code>:INHERIT_TYPE</code> '
                         f'{link(PREFIX, inherit["values"][0])} on line {e(inherit["line"])}. Which of the parent\'s '
                         "values this setup ends up with is not resolved here, so only its own declarations are shown. "
                         f'The record copy is {routine_ref("copy")}.</p></div>')
        parts.append(f"<h3>Declarations, as written</h3>{declarations(record)}</section>")
    parts.append("</body></html>\n")
    return "\n".join(parts)


def check_anchors(page):
    """Refuse a page on which two ids coincide."""
    repeated = sorted(key for key, count in Counter(ID_PATTERN.findall(page)).items() if count > 1)
    require(not repeated, "These page anchors are not unique: " + ", ".join(repeated))


def build(setups_path, pe_path, output, revision=None, entrance=False, evidence_path=EVIDENCE, selected=SELECTED,
          car_usage=None, game_dir=None):
    """Read and check every input, then write the page to `output`; return the number of setups.

    evidence_path is the field-evidence.json whose sites the routines page beside the page anchors, and selected the
    directory of disassembly files it gives a section each. entrance=True adds the entrance page to the nav bar, for
    scripts/build_research.py. car_usage, when given, is text_database.car_usage() of the cars' references: each setup
    section then lists the cars that name it, linked to cars.html, which must be beside the page. game_dir, when given,
    is the extracted game directory holding CARSETUP.DAT, verified against setups.json's SHA-256 and line by line.
    """
    database = load_json(setups_path, "Setup database (run scripts/text_database.py first)")
    pe = load_json(pe_path, "PE metadata")
    check_pe(pe)
    check_records(database)
    if game_dir is not None:
        source = Path(game_dir) / database["source"]
        require(source.is_file(), f"{database['source']} not found under {game_dir} "
                                  "(run scripts/acquire_demo.py inputs --legacy-demo)")
        check_source(database, source.read_bytes())
    check_sites(load_json(evidence_path, "Field evidence (analysis/selected/field-evidence.json)"))
    require(Path(selected).is_dir(), f"Disassembly directory not found: {selected}")
    check_routine_files(routine_index.disassembly_files(selected))
    users = None if car_usage is None else check_car_users(car_usage, DATABASE, database["records"])
    page = render(database, pe, revision or producer_revision(), entrance, users)
    check_anchors(page)
    Path(output).parent.mkdir(parents=True, exist_ok=True)
    Path(output).write_text(page, encoding="utf-8")
    return len(database["records"])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--setups", type=Path, default=DEFAULT_INPUT,
                        help="setups.json written by scripts/text_database.py (default: %(default)s)")
    parser.add_argument("--game", type=Path, default=DEFAULT_GAME,
                        help="Extracted Program_Executable_Files directory holding CARSETUP.DAT, checked against "
                             "setups.json (default: %(default)s)")
    parser.add_argument("--pe", type=Path, default=REPO_ROOT / "analysis/pe-metadata.json",
                        help="fr3.exe identity (default: %(default)s)")
    parser.add_argument("--evidence", type=Path, default=EVIDENCE,
                        help="Byte-checked sites the page links to on routines.html (default: %(default)s)")
    parser.add_argument("--selected", type=Path, default=SELECTED,
                        help="Disassembly files the routines page gives a section each (default: %(default)s)")
    parser.add_argument("--output", type=Path, default=REPO_ROOT / "artifacts/dossier" / PAGE,
                        help="Page to write, next to cars.html and routines.html; keep it out of Git, it holds game "
                             "data (default: %(default)s)")
    args = parser.parse_args()
    try:
        count = build(args.setups, args.pe, args.output, evidence_path=args.evidence, selected=args.selected,
                      game_dir=args.game)
    except (ValueError, KeyError, TypeError, AttributeError, OSError) as error:
        raise SystemExit(f"setup_dossier.py: {error}") from None
    print(f"Wrote {count} setups to {args.output}")


if __name__ == "__main__":
    main()
