"""Generate the offline "Brakes" research page, brakes.html.

Inputs, all produced elsewhere and only read here:
  * brakes.json from scripts/text_database.py: `records`, plus the BRAKDATA.DAT path and SHA-256.
  * BRAKDATA.DAT itself under the extracted game directory (when passed via `--game` / `game_dir`, as the CLI default
    and scripts/build_research.py do), verified against brakes.json's SHA-256 so exact written tokens (`0000.0`,
    `0.3000`) survive without changing brakes.json.
  * analysis/selected/field-evidence.json: the byte-checked sites the page links to on the routines page.
  * analysis/selected/*.asm: the disassembly files the routines page (scripts/routine_index.py) gives a section each,
    asm-<file stem>. The brake loader, record copy and lookup are exported there (load_brake_database.asm,
    copy_brake_record.asm, find_brake_record.asm) but are not annotated routines in analysis/annotated/status.json,
    so the page links those file sections rather than routine sections.
  * analysis/pe-metadata.json: the executable's identity.

The page is a static HTML file with inline CSS, no JavaScript and no external resources other than the rights-holder
notice's two links. It has:
  * a "Loaded by" line linking the brake loader, record copy and lookup to their file sections on routines.html;
  * a "Where each field is stored" table: one row per tag in BRAKE_FIELD_STORES, in payload offset order, with the id
    brake-store-<TAG>: the payload offsets it writes, their width and Fr3BrakeRecord field (analyst labels), its
    `cmp eax, <id>` dispatch site (and the selecting jg after a range compare), and per offset the float reader call
    and the fstp that stores it, each linked to routines.html#site-<va>. The paragraph above it gives the
    INHERIT_TYPE path and copy (BRAKE_COPY), which are byte-checked, and says, from the data, how many brakes declare
    :INHERIT_TYPE;
  * a summary table and one section per brake, brake-<name>, with its declarations exactly as written, in line
    order, each row with the id brake-<name>-line-<n>. A brake's :INHERIT_TYPE is labelled unresolved, as a gearbox's
    is: no parent value is copied into a child here.

Given the cars' reverse index (text_database.car_usage(), as scripts/build_research.py passes it), each brake section
also gets a "Used by cars" block, brake-<name>-used-by: the cars whose CAR_BRAKE_TYPE names the brake, in CARDATA.DAT
order, each linked to cars.html#car-<name> and cars.html#car-store-CAR_BRAKE_TYPE with the reference's basis. Without
it, as from the command line, the page has no such block.

Values are shown as declared: no units, physics or menu meaning are claimed.

The script refuses to write the page, and exits non-zero, when an input is missing or malformed: `records` that are
not a list, a record without `type`, `line` or `fields`, duplicate brake names, an :INHERIT_TYPE that does not name an
earlier brake, a linked site missing from field-evidence.json, PE metadata without `sha256`, or a brake routine whose
disassembly file (and so its asm-<stem> section on the routines page) is missing or does not start at its entry VA.
"""
import argparse
import hashlib
from pathlib import Path

from dossier_common import (ROUTINES_PAGE, STYLE, anchor, check_car_users, check_pe, declarations, e, link, load_json,
                            page_start, producer_revision, site_link, used_by_scope, used_by_section)
from record_dossier import EXTRA_STYLE, INHERIT_NOTE, UNTAGGED_NOTE, check_records, sites_html
import routine_index
from text_database import (BRAKE_COPIED_ONLY, BRAKE_COPY, BRAKE_FIELD_STORES, BRAKE_LOADER_SPAN, BRAKE_LOOKUP,
                           BRAKE_RECORD_SIZE, FLOAT_READER, REPO_ROOT, lines_of, require, value)

PAGE = "brakes.html"
PREFIX = "brake"
DATABASE = "brakes"
SOURCE_FILE = "BRAKDATA.DAT"
DEFAULT_INPUT = REPO_ROOT / "artifacts/text-databases/brakes.json"
DEFAULT_GAME = REPO_ROOT / "inputs/extracted/Program_Executable_Files"
EVIDENCE = REPO_ROOT / "analysis/selected/field-evidence.json"
SELECTED = REPO_ROOT / "analysis/selected"
# The brake routines the page links, by role: the disassembly file whose section on the routines page it links, and
# the entry VA that file's export span must start at.
ROUTINE_FILES = {"load": ("load_brake_database.asm", BRAKE_LOADER_SPAN[0]),
                 "copy": ("copy_brake_record.asm", BRAKE_COPY["span"][0]),
                 "lookup": ("find_brake_record.asm", int(BRAKE_LOOKUP["routine"], 16))}
# Like the cars page: the store table scrolls on its own and long hashes wrap, so a phone-width page does not scroll
# sideways.
WIDE_STYLE = ".wide { overflow-x: auto; }\ndd code { overflow-wrap: anywhere; }\n"
SCOPE = ("Scope: values are shown exactly as declared in <code>BRAKDATA.DAT</code>, in line order. The meaning, units "
         "and physics of the values are not established, and nothing is computed from them. Brake inheritance "
         "(<code>:INHERIT_TYPE</code>) is not resolved here: a brake that declares it is labelled unresolved and no "
         "parent value is copied into it.")


def store_anchor(tag):
    """The id of brake tag `tag`'s row in the "Where each field is stored" table."""
    return anchor(PREFIX, "store", tag)


def brake_tags():
    """The tags in BRAKE_FIELD_STORES, in payload order of their lowest offset (+0x14 to +0x30)."""
    return sorted(BRAKE_FIELD_STORES,
                  key=lambda tag: min(int(offset, 16) for offset in BRAKE_FIELD_STORES[tag]["offsets"]))


def copy_site_vas():
    """The INHERIT_TYPE path's sites the page links: the compare, the parent name read, the lookup call and the copy
    call."""
    return [BRAKE_COPY["compare"], BRAKE_COPY["read_name"]["call"], BRAKE_COPY["find_parent"]["call"],
            BRAKE_COPY["call"]]


def site_vas():
    """Every byte-checked site the page links: each tag's compare, selecting jg, reader calls and stores, and the
    INHERIT_TYPE path's sites."""
    vas = set(copy_site_vas())
    for entry in BRAKE_FIELD_STORES.values():
        vas |= {entry["compare"], *([entry["after_range"]] if "after_range" in entry else [])}
        vas |= {va for store in entry["offsets"].values() for va in (store["read"], *store["sites"])}
    return {int(va, 16) for va in vas}


def check_sites(evidence):
    """Refuse a linked brake site that field-evidence.json, which the routines page anchors, lacks."""
    require(isinstance(evidence, list) and all(isinstance(site, dict) and isinstance(site.get("va"), int)
                                               for site in evidence), "field-evidence.json must be a list of sites")
    missing = sorted(site_vas() - {site["va"] for site in evidence})
    require(not missing, "These linked brake sites are not in field-evidence.json: "
                         + ", ".join(f"0x{va:08x}" for va in missing))


def check_routine_files(files):
    """Refuse a brake routine whose disassembly file is missing or starts elsewhere; return {role: file name}.

    files is routine_index.disassembly_files() of the directory the routines page indexes: it gives every one of them
    a section, asm-<file stem>, which the page links.
    """
    spans = {item["name"]: item["start"] for item in files}
    found = {}
    for role, (name, va) in ROUTINE_FILES.items():
        require(name in spans, f"The routines page has no section {routine_index.file_anchor(name)}: {name}, the brake "
                               f"{role} routine this page links to, is not among the disassembly files")
        require(spans[name] == va, f"{name}, the brake {role} routine this page links to, starts at "
                                   f"0x{spans[name]:08x}, not 0x{va:08x}")
        found[role] = name
    return found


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
    """What the data says about inheritance: no brake declares :INHERIT_TYPE, or which ones do, unresolved."""
    found = inheriting(records)
    if not found:
        return (f"No brake in <code>{SOURCE_FILE}</code> declares <code>:INHERIT_TYPE</code>, so no brake's values "
                "depend on the copy.")
    names = ", ".join(link(PREFIX, record["type"]) for record in found)
    return (f'<span class="label">unresolved</span>: {len(found)} brake{"" if len(found) == 1 else "s"} in '
            f"<code>{SOURCE_FILE}</code> declare{'s' if len(found) == 1 else ''} <code>:INHERIT_TYPE</code> "
            f"({names}). Which of the parent's values each ends up with is not resolved here, so only its own "
            "declarations are shown.")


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


def store_section(records):
    """The table of where the brake loader stores each tag, linked to its byte-checked sites.

    Each row has the id store_anchor(tag), one per BRAKE_FIELD_STORES tag in payload offset order.
    """
    rows = []
    for tag in brake_tags():
        entry = BRAKE_FIELD_STORES[tag]
        compare = site_link(int(entry["compare"], 16))
        if "after_range" in entry:
            compare += f', then <code>jg</code> {site_link(int(entry["after_range"], 16))}'
        reads = "<br>".join(f"<code>+ {e(offset)}</code>: {site_link(int(store['read'], 16))}"
                            for offset, store in entry["offsets"].items())
        stores = "<br>".join(f"<code>+ {e(offset)}</code>: {sites_html(store['sites'])}"
                             for offset, store in entry["offsets"].items())
        rows.append(f'<tr id="{e(store_anchor(tag))}"><td><code>{e(tag)}</code></td>'
                    f'<td>{offsets_html(entry, "offset")}</td><td>{offsets_html(entry, "width")}</td>'
                    f'<td>{offsets_html(entry, "field")}</td>'
                    f'<td><code>cmp eax, 0x{entry["id"]:x}</code> {compare}</td><td>{reads}</td>'
                    f"<td>{stores}</td></tr>")
    copied_only = ", ".join(f"<code>+ {e(offset)}</code>" for offset in BRAKE_COPIED_ONLY)
    return ('<h2 id="field-stores">Where each field is stored</h2>'
            f'<p>The loader {routine_ref("load")} stores each tag into the <code>0x{BRAKE_RECORD_SIZE:x}</code>-byte '
            "record as it parses it. Each value is read with the float reader at "
            f"<code>0x{FLOAT_READER:08x}</code> and stored with <code>fstp</code>, one call per payload offset, so "
            "a tag with two offsets reads two values, stored first then second. Each row gives the payload offsets, "
            "their width and <code>Fr3BrakeRecord</code> field (an analyst label for the tag's first or second value), "
            "the tag-ID compare that selects the handler, the reader call and the store for each offset, each linked "
            "to its byte-checked site on the routines page. Where the compare is a range compare, the handler is "
            "selected by the <code>jg</code> after its <code>jge</code> not jumping.</p>"
            f'<p><code>:INHERIT_TYPE</code> (<code>cmp eax, 0x{BRAKE_COPY["id"]:x}</code> '
            f'{site_link(int(BRAKE_COPY["compare"], 16))}) reads the parent\'s name '
            f'({site_link(int(BRAKE_COPY["read_name"]["call"], 16))}), looks it up with {routine_ref("lookup")} '
            f'({site_link(int(BRAKE_COPY["find_parent"]["call"], 16))}) and calls the record copy '
            f'{routine_ref("copy")} ({site_link(int(BRAKE_COPY["call"], 16))}), which copies '
            f"<code>+ 0x14</code> to <code>+ 0x33</code> from the parent: every offset below, plus {copied_only}, "
            "which no tag stores. It stores no parent address. That path and copy are byte-checked. "
            f"{inherit_summary(records)}</p>"
            '<div class="wide"><table><tr><th>Tag</th><th>Offsets</th><th>Width</th><th>Field</th><th>Compare</th>'
            f'<th>Read</th><th>Store</th></tr>{"".join(rows)}</table></div>')


def written_tokens(database, data):
    """Check `data` against `database['sha256']` and return `{line: [written value tokens]}` for every inline field.

    Refuses a hash mismatch, a mismatched tag line, or a written token that does not parse to the value `brakes.json`
    holds, so exact source tokens (such as `0000.0` and `0.3000`) survive without changing `brakes.json`.
    """
    require(hashlib.sha256(data).hexdigest() == database["sha256"],
            f"{database['source']} does not match brakes.json's SHA-256 (rerun scripts/text_database.py)")
    lines = dict(lines_of(data))
    written = {}
    for record in database["records"]:
        where = f"brake {record['type']!r} (line {record['line']})"
        for tag, field in record["fields"].items():
            if tag == "INHERIT_TYPE" or field["rows"]:
                continue
            line = field["line"]
            tokens = lines.get(line, [])
            count = len(field["values"])
            require(len(tokens) == 1 + count and tokens[0] == f":{tag}",
                    f"{where}: line {line} of {database['source']} is not ':{tag}' and {count} value"
                    f"{'s' if count != 1 else ''} (rerun scripts/text_database.py)")
            for token, declared in zip(tokens[1:], field["values"], strict=True):
                parsed = value(token, line)
                require(type(parsed) is type(declared) and parsed == declared,
                        f"{where}: line {line} of {database['source']} declares {token!r}, but brakes.json holds "
                        f"{declared!r} (rerun scripts/text_database.py)")
            written[line] = tokens[1:]
    return written


def render(database, pe, revision, entrance=False, users=None, written=None):
    """Return the page. build() must have accepted the inputs first.

    users, when given, is check_car_users()'s {brake: [(car, tag, basis)]}: each brake section then gets a "Used by
    cars" block. Without it the page has none and does not mention the cars. written, when given, is written_tokens()'s
    {line: [source tokens]} from the verified BRAKDATA.DAT.
    """
    records = database["records"]
    inherits = bool(inheriting(records))
    parts = [page_start("Ford Racing 3 demo brake dossier", PAGE, STYLE + EXTRA_STYLE + WIDE_STYLE, entrance),
             "<h1>Ford Racing 3 demo: brake dossier</h1><dl>",
             f'<dt>Executable</dt><dd><code>{e(pe.get("file", "fr3.exe"))}</code> SHA-256 <code>{e(pe["sha256"])}</code>, '
             f'PE timestamp {e(pe.get("timestamp_header_utc", "unknown"))}</dd>',
             f'<dt>Brake database</dt><dd><code>{e(database["source"])}</code> '
             f'SHA-256 <code>{e(database["sha256"])}</code></dd>',
             f"<dt>Producer revision</dt><dd><code>{e(revision)}</code> (<code>scripts/brake_dossier.py</code>)</dd>",
             f"<dt>Records</dt><dd>{len(records)}</dd>",
             f'<dt>Loaded by</dt><dd>{routine_ref("load")}; record copy {routine_ref("copy")}; lookup '
             f'{routine_ref("lookup")}; their disassembly on the routines page. These are exported disassembly '
             "files, not annotated routines; their labels are analyst-assigned, not original symbols.</dd></dl>",
             f'<p class="scope">{SCOPE}</p>']
    if users is not None:
        parts.append(used_by_scope(DATABASE, "brake"))
    parts.append(store_section(records))
    parts.append("<h2>Summary</h2><table><tr><th>Record</th><th>Line</th>"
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
                         "values this brake ends up with is not resolved here, so only its own declarations are shown. "
                         f'The record copy is {routine_ref("copy")}.</p></div>')
        parts.append("<h3>Declarations, as written</h3>"
                     f'{declarations(record, PREFIX, INHERIT_NOTE, UNTAGGED_NOTE.format(""), row_ids=True, written=written)}'
                     "</section>")
    parts.append("</body></html>\n")
    return "\n".join(parts)


def build(brakes_path, pe_path, output, revision=None, entrance=False, evidence_path=EVIDENCE, selected=SELECTED,
          car_usage=None, game_dir=None):
    """Read and check every input, then write the page to `output`; return the number of brakes.

    evidence_path is the field-evidence.json whose sites the routines page beside the page anchors, and selected the
    directory of disassembly files it gives a section each. entrance=True adds the entrance page to the nav bar, for
    scripts/build_research.py. car_usage, when given, is text_database.car_usage() of the cars' references: each brake
    section then lists the cars that name it, linked to cars.html, which must be beside the page. game_dir, when given,
    is the extracted game directory holding BRAKDATA.DAT, verified against brakes.json's SHA-256 so exact written
    tokens (`0000.0`, `0.3000`) are rendered.
    """
    database = load_json(brakes_path, "Brake database (run scripts/text_database.py first)")
    pe = load_json(pe_path, "PE metadata")
    check_pe(pe)
    check_records(database, "brakes.json")
    written = None
    if game_dir is not None:
        source = Path(game_dir) / database["source"]
        require(source.is_file(), f"{database['source']} not found under {game_dir} "
                                  "(run scripts/acquire_demo.py inputs --legacy-demo)")
        written = written_tokens(database, source.read_bytes())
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
    parser.add_argument("--brakes", type=Path, default=DEFAULT_INPUT,
                        help="brakes.json written by scripts/text_database.py (default: %(default)s)")
    parser.add_argument("--game", type=Path, default=DEFAULT_GAME,
                        help="Extracted Program_Executable_Files directory holding BRAKDATA.DAT, to preserve exact "
                             "written numeric tokens (default: %(default)s)")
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
        count = build(args.brakes, args.pe, args.output, evidence_path=args.evidence, selected=args.selected,
                      game_dir=args.game)
    except (ValueError, KeyError, TypeError, AttributeError, OSError) as error:
        raise SystemExit(f"brake_dossier.py: {error}") from None
    print(f"Wrote {count} brakes to {args.output}")


if __name__ == "__main__":
    main()
