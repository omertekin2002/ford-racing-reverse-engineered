"""HTML and input helpers shared by the offline dossier generators.

scripts/car_page.py, scripts/tyre_dossier.py, scripts/record_dossier.py, scripts/brake_dossier.py,
scripts/body_dossier.py, scripts/setup_dossier.py, scripts/record_compare.py, scripts/pcg_catalogue.py, scripts/routine_index.py and
scripts/open_questions.py write static pages with inline CSS, no JavaScript and no external resources other than the two links in
the rights-holder notice. Every piece of input text goes through e() before it reaches
the page. scripts/build_research.py writes all of them, plus the entrance page, into
one directory.

The car, tyre, engine, gearbox, brake, body and setup pages link the routines and byte-checked sites they cite
to their sections on the sibling routines page with routine_link() and site_link().
They look each routine's label up in analysis/annotated/status.json by entry VA with
routine_labels() and routine_label(), which refuse a routine that is missing or
labelled differently there, so a broken link fails the build instead of shipping.
"""
import html
import json
import os
from pathlib import Path
import re
import subprocess

from fr3_common import DEMO_PAGE
from text_database import CAR_PAGED_REFERENCES, REPO_ROOT, require
from verify_web import ISSUES_PAGE, RIGHTS_CREDIT

STYLE = """
body { font: 15px/1.45 system-ui, sans-serif; margin: 2em auto; max-width: 72em; padding: 0 1em; color: #1b1b1b; }
code, .num { font-family: ui-monospace, monospace; font-size: 0.92em; }
table { border-collapse: collapse; margin: 0.5em 0 1em; }
th, td { border: 1px solid #c8c8c8; padding: 0.2em 0.5em; text-align: left; vertical-align: top; }
th { background: #f0f0f0; }
table.rows td { border-color: #e2e2e2; padding: 0 0.4em; text-align: right; }
section.tyre { border-top: 2px solid #888; margin-top: 2em; }
details { margin: 0.3em 0; }
summary { cursor: pointer; }
.scope, .unresolved { background: #fff6dd; border-left: 4px solid #d8a400; padding: 0.4em 0.8em; }
.label { font-weight: bold; text-transform: uppercase; }
:target { outline: 3px solid #3b7ddd; }
.rights { background: #eef3fb; border-left: 4px solid #3b7ddd; margin: 1em 0; padding: 0.2em 0.8em; }
.rights h2 { font-size: 1.05em; margin: 0.5em 0 0.2em; }
"""
# The research pages, as written next to each other in one directory, in navigation order. index.html is the
# "Explore findings" entrance that scripts/build_research.py writes.
INDEX_PAGE = "index.html"
PAGES = ((INDEX_PAGE, "Explore findings"), ("cars.html", "Cars"), ("engines.html", "Engines"), ("gearboxes.html", "Gearboxes"),
         ("compare.html", "Compare records"), ("tyres.html", "Tyres"), ("brakes.html", "Brakes"), ("bodies.html", "Bodies"), ("setups.html", "Setups"), ("pcg.html", "PCG catalogue"), ("routines.html", "Routines"),
         ("questions.html", "Open questions"))
# The open questions that scripts/open_questions.py writes up, and what each one is about. The engine, tyre and PCG
# pages link their unresolved label for each case to its anchor on QUESTIONS_PAGE; open_questions.py refuses to
# write the page when its inputs no longer show the case described here.
QUESTIONS_PAGE = "questions.html"
INDIGO_ANCHOR, SOUND_ANCHOR, PCG_ANCHOR = "indigo", "sound-words", "pcg-extra-bytes"
INDIGO_RECORD = "INDIGO"
INDIGO_TOKENS = ("INHERIT_TYPE", "DEFAULT_TRACK")
PCG_QUESTION_ENTRIES = ("_loadbar", "_loadbr2")
PCG_QUESTION_EXTRA = 1024
# The cars page (scripts/car_page.py). The engine, gearbox, tyre, brake, body and setup pages and the Compare records page link the cars
# that name each record to their sections there (car-<name>) and to the car loader's row for the tag (car-store-<TAG>).
CARS_PAGE = "cars.html"
USED_BY = "used-by"
# The routines page (scripts/routine_index.py), the analyst-labelled routines it indexes, and the checks on them.
ROUTINES_PAGE = "routines.html"
ROUTINE_STATUS = REPO_ROOT / "analysis/annotated/status.json"
STATUS_FIELDS = {"entry_va": str, "label": str, "signature": str, "return_storage": str, "parameter_storage": list,
                 "decompiled": bool, "error": str}
ENTRY_VA = re.compile(r"[0-9a-f]{8}")
# Labels become anchors, so they are limited to characters that need no escaping in a URL fragment.
LABEL = re.compile(r"[A-Za-z_][A-Za-z0-9_.-]*")
# The id of the tyre page's note on the sound table's leading words.
SOUND_NOTE_ID = "sound-table-words"
# The external links a research page may carry; both sit in the rights-holder notice.
NOTICE_LINKS = (DEMO_PAGE, ISSUES_PAGE)
NOTICE_ID = "rights-notice"
# The notice's heading. A page whose anchors come from its data must reserve both ids.
NOTICE_TITLE_ID = "rights-title"
UNTAGGED_NOTE = " kept verbatim, not applied"


def load_json(path, label):
    require(Path(path).is_file(), f"{label} not found: {path}")
    return json.loads(Path(path).read_text(encoding="utf-8"))


def check_fields(value, fields, label):
    """Reject malformed JSON containers with a field-specific diagnostic."""
    require(isinstance(value, dict), f"{label} must be an object")
    for key, kind in fields.items():
        require(key in value, f"{label} has no {key!r}")
        require(isinstance(value[key], kind), f"{label}.{key} has the wrong type")


def check_pe(pe):
    require(isinstance(pe, dict) and pe.get("sha256"), "PE metadata has no sha256")


def producer_revision():
    try:
        result = subprocess.run(["git", "-C", str(REPO_ROOT), "rev-parse", "HEAD"], capture_output=True, text=True,
                                check=False, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return "unknown"
    revision = result.stdout.strip()
    return revision if result.returncode == 0 and revision else "unknown"


def relative_href(target, output):
    return Path(os.path.relpath(target, Path(output).resolve().parent)).as_posix()


def e(text):
    return html.escape(str(text), quote=True)


def anchor(prefix, name, part=None):
    return f"{prefix}-{name}-{part}" if part else f"{prefix}-{name}"


def link(prefix, name, part=None):
    return f'<a href="#{e(anchor(prefix, name, part))}">{e(name)}</a>'


def nav(current, entrance=False):
    """Return the link bar between the sibling research pages; `current` is this page's file name.

    The entrance page (index.html) is listed only when `entrance` is true: scripts/build_research.py writes it,
    the standalone generators do not.
    """
    items = [f"<strong>{e(title)}</strong>" if page == current else f'<a href="{e(page)}">{e(title)}</a>'
             for page, title in PAGES if entrance or page != INDEX_PAGE]
    return f'<nav>Research: {" | ".join(items)}</nav>'


def question_link(anchor_id, text="open question"):
    """Return a link to one section of the Open questions page, from a sibling research page."""
    return f'<a href="{e(QUESTIONS_PAGE)}#{e(anchor_id)}">{e(text)}</a>'


def site_anchor(va):
    """The routines page's id for the byte-checked site at `va`."""
    return f"site-{va:08x}"


def routine_link(label, text=None):
    """Return a link to one routine's section on the routines page, from a sibling research page.

    The link text, `label` unless `text` is given, is shown as code.
    """
    return f'<a href="{e(ROUTINES_PAGE)}#{e(label)}"><code>{e(label if text is None else text)}</code></a>'


def site_link(va):
    """Return a link to the byte-checked site at `va` on the routines page, showing its VA."""
    return f'<a href="{e(ROUTINES_PAGE)}#{e(site_anchor(va))}"><code>0x{va:08x}</code></a>'


def check_status(status):
    """Check status.json; return its routines in order, each with its entry VA as an integer under "va"."""
    require(isinstance(status, list) and status, "status.json must be a non-empty list")
    routines, vas, labels = [], set(), set()
    for i, item in enumerate(status):
        where = f"status.json[{i}]"
        check_fields(item, STATUS_FIELDS, where)
        require(ENTRY_VA.fullmatch(item["entry_va"]), f"{where}.entry_va must be 8 lowercase hex digits: "
                                                      f"{item['entry_va']!r}")
        require(LABEL.fullmatch(item["label"]), f"{where}.label {item['label']!r} is not usable as an anchor")
        require(all(isinstance(value, str) for value in item["parameter_storage"]),
                f"{where}.parameter_storage must be a list of strings")
        require(item["entry_va"] not in vas, f"status.json lists entry VA {item['entry_va']} twice")
        require(item["label"] not in labels, f"status.json lists label {item['label']!r} twice")
        vas.add(item["entry_va"])
        labels.add(item["label"])
        routines.append({**item, "va": int(item["entry_va"], 16)})
    return routines


def routine_labels(status_path):
    """Read and check status.json as the routines page does; return {entry VA as an integer: label}."""
    return {routine["va"]: routine["label"]
            for routine in check_status(load_json(status_path, "Annotated status (analysis/annotated/status.json)"))}


def routine_label(labels, va, role, expected=None):
    """Return the label status.json gives the routine at entry VA `va`, which a page links as its `role`.

    Refuse when status.json has no routine there, or, when `expected` is given, labels it differently: the page
    would link a section the routines page does not have, or name a routine it does not show.
    """
    require(va in labels, f"status.json has no routine at entry VA 0x{va:08x}, the {role} this page links to "
                          "on the routines page")
    require(expected is None or labels[va] == expected,
            f"status.json labels entry VA 0x{va:08x}, the {role} this page links to, {labels[va]!r}, not {expected!r}")
    return labels[va]


def is_indigo_line(record, item):
    """True for the colon-less line the Open questions page writes up: INDIGO's untagged INDIGO_TOKENS."""
    return record["type"] == INDIGO_RECORD and tuple(item["tokens"]) == INDIGO_TOKENS


def basis_html(basis):
    """The label of an applied colon-less line's basis (`static instruction evidence`), linked to its question."""
    return f'<a href="{e(basis["question"])}"><span class="label">{e(basis["label"])}</span></a>'


def is_pcg_question(entry):
    """True for a PCG graphic whose extra bytes the Open questions page writes up."""
    return entry["name"] in PCG_QUESTION_ENTRIES and entry["extra_bytes"] == PCG_QUESTION_EXTRA


def rights_notice():
    """Return the rights-holder notice, worded as on the browser preview (web/index.html).

    Every research page carries it before its main content; scripts/build_research.py checks that.
    """
    return (f'<aside id="{NOTICE_ID}" class="rights" aria-labelledby="{NOTICE_TITLE_ID}">'
            f'<h2 id="{NOTICE_TITLE_ID}">Unofficial research findings</h2>'
            "<p>This fan project is not affiliated with or endorsed by the rights holders. "
            f"{e(RIGHTS_CREDIT)}</p>"
            f'<p><a href="{e(DEMO_PAGE)}" rel="noopener">Get the official demo download</a> · Rights holders can '
            f'<a href="{e(ISSUES_PAGE)}" rel="noopener">request removal through the project’s issues</a>.</p></aside>')


def page_start(title, current, style=STYLE, entrance=False):
    """Return a research page's head, nav bar and rights-holder notice, up to where its main content starts."""
    return (f'<!DOCTYPE html>\n<html lang="en"><head><meta charset="utf-8">'
            f'<title>{e(title)}</title><style>{style}</style></head><body>\n{nav(current, entrance)}\n'
            f'{rights_notice()}')


def rows_table(rows):
    body = "".join("<tr>" + "".join(f'<td class="num">{e(cell)}</td>' for cell in row) + "</tr>" for row in rows)
    return f'<table class="rows">{body}</table>'


def line_anchor(prefix, name, line):
    """The id of the declarations row for line `line` of record `name`, when declarations() gives rows ids."""
    return anchor(prefix, name, f"line-{line}")


def declarations(record, prefix, inherit_note="", untagged_note=UNTAGGED_NOTE, row_ids=False, written=None):
    """Return the record's fields, :SOUND_INFO entries and untagged lines as table rows, in line order.

    :INHERIT_TYPE links to the parent's `prefix` anchor, followed by inherit_note. Untagged lines are
    shown verbatim followed by untagged_note, or by untagged_note(record, item) when it is callable. Both notes are
    HTML, not escaped here. row_ids=True gives each row the id line_anchor(prefix, record name, line). written, when
    given, maps line numbers to exact source value tokens so formatting like `0000.0` or `0.3000` is preserved.
    """
    items = []
    for tag, field in record["fields"].items():
        if tag == "INHERIT_TYPE":
            shown = "parent " + link(prefix, field["values"][0]) + inherit_note
        elif field["rows"]:
            shown = f'{len(field["rows"])} rows &times; {len(field["rows"][0])} columns' + rows_table(field["rows"])
        else:
            tokens = written[field["line"]] if written and field["line"] in written else map(str, field["values"])
            shown = f'<span class="num">{e(" ".join(tokens))}</span>'
        items.append((field["line"], f":{tag}", shown))
    for entry in record.get("sound_info", []):
        shown = (f'type <code>{e(entry["type"])}</code>, {e(entry["value_count"])} values, '
                 f'START_RPM <span class="num">{e(entry["start_rpm"])}</span>' + rows_table(entry["rows"]))
        items.append((entry["line"], ":SOUND_INFO", shown))
    for item in record.get("untagged", []):
        note = untagged_note(record, item) if callable(untagged_note) else untagged_note
        items.append((item["line"], "(untagged)", f'<code>{e(" ".join(item["tokens"]))}</code>{note}'))
    def row(line):
        return f' id="{e(line_anchor(prefix, record["type"], line))}"' if row_ids else ""
    body = "".join(f"<tr{row(line)}><td>{e(line)}</td><td><code>{e(tag)}</code></td><td>{shown}</td></tr>"
                   for line, tag, shown in sorted(items, key=lambda item: item[0]))
    return f"<table><tr><th>Line</th><th>Tag</th><th>Values</th></tr>{body}</table>"


def car_anchor(name):
    """The id of car `name`'s section on the cars page."""
    return anchor("car", name)


def car_store_anchor(tag):
    """The id of the cars page's row for how the car loader resolves reference tag `tag`."""
    return anchor("car", "store", tag)


def car_tags(database):
    """The car reference tags that name a record of `database` (engines, gearboxes, tyres, brakes, bodies, setups), in
    CAR_PAGED_REFERENCES order: CAR_FRONT_TYRE_TYPE before CAR_BACK_TYRE_TYPE."""
    return tuple(tag for tag, entry in CAR_PAGED_REFERENCES.items() if entry["database"] == database)


def used_by_anchor(prefix, name):
    """The id of the "Used by cars" block in record `name`'s section."""
    return anchor(prefix, name, USED_BY)


def check_car_users(usage, database, records):
    """Return usage[database], the cars naming each record (text_database.car_usage()), after checking it fits.

    Refuse a usage without `database` and one naming a record `records` lacks. The block's id cannot be another
    record's section id: record names hold no "-" (text_database.parse()).
    """
    require(isinstance(usage, dict) and isinstance(usage.get(database), dict),
            f"The cars' reverse index has no {database} entry")
    names = {record["type"] for record in records}
    unknown = sorted(set(usage[database]) - names)
    require(not unknown, f"The cars name {database} records that are not in the database: " + ", ".join(unknown))
    return usage[database]


def used_by_scope(database, noun):
    """The paragraph saying what a record page's "Used by cars" blocks list, and what they do not."""
    tags = " or ".join(f"<code>{e(tag)}</code>" for tag in car_tags(database))
    return (f'<p class="scope">Used by cars: each {e(noun)} section lists the cars in <code>CARDATA.DAT</code> whose '
            f"{tags} names it, in file order, each linked to its section on the "
            f'<a href="{CARS_PAGE}">cars page</a>, with the row of the cars page\'s table of how the car loader resolves '
            "that tag and the reference's basis: <em>resolved by the loader's lookup (byte-checked)</em> only when "
            "every site of that path is byte-checked, otherwise <em>declared by name</em>. Only a car that names a "
            "record directly is listed: a car is never listed under the record its record inherits from through "
            "<code>:INHERIT_TYPE</code>, so a parent no car names says it is not named by any car. No units, physics "
            "or menu meaning are claimed.</p>")


def used_by_section(prefix, name, users, database):
    """The "Used by cars" block of record `name`, with the id used_by_anchor(prefix, name).

    users is the record's [(car, tag, basis)] from text_database.car_usage(), or empty. Each of the database's tags
    gets a table of the cars it names, or a line saying no car's tag names it.
    """
    heading = f'<h3 id="{e(used_by_anchor(prefix, name))}">Used by cars</h3>'
    if not users:
        return heading + "<p>Not named by any car in <code>CARDATA.DAT</code>.</p>"
    parts = [heading]
    for tag in car_tags(database):
        found = [(car, basis) for car, user_tag, basis in users if user_tag == tag]
        store = f'<a href="{CARS_PAGE}#{e(car_store_anchor(tag))}"><code>{e(tag)}</code></a>'
        if not found:
            parts.append(f"<p>{store}: not named by any car in <code>CARDATA.DAT</code>.</p>")
            continue
        rows = "".join(f'<tr><td><a href="{CARS_PAGE}#{e(car_anchor(car))}">{e(car)}</a></td><td>{store}</td>'
                       f'<td><span class="label">{e(basis)}</span></td></tr>' for car, basis in found)
        parts.append(f"<p>{store}: {len(found)} car{'' if len(found) == 1 else 's'}.</p>"
                     f"<table><tr><th>Car</th><th>How the car loader resolves it</th><th>Basis</th></tr>{rows}</table>")
    return "".join(parts)
