#!/usr/bin/env python3
"""Render docs/PARITY.md from docs/parity.json — and refuse a row that does not hold.

  python3 tools/parity_overview.py            # rewrite docs/PARITY.md
  python3 tools/parity_overview.py --check    # exit 1 when the file is not what the data renders
  python3 tools/parity_overview.py --counts   # the per-class counts as JSON (for the roadmap comment)

The overview is the owner's contract in one table: micronuts is to have, long
term, the same functionality, features and behaviour as nucula (the C firmware);
micronuts may have more. So every row is one of:

  same           both have it, and the row names a test or says "untested"
  must-match     nucula has it, micronuts must have it; open. Carries a test or "untested".
  micronuts-only extra in micronuts; allowed by the contract
  by-design      no counterpart because the hardware or the design makes it moot; the note says why
  open           not yet determined

A row is admitted only with a class, a statement on both sides, and citations
`owner/repo:path:line[-end]` (code) or `owner/repo#123` (issue or pull request)
on the nucula side always, on the micronuts side for `same` and `micronuts-only`
rows; the other classes may cite an absence (`absence`: the grep that found
nothing) instead. A `must-match` row carries `test` (a test citation) or the
literal "untested". Stdlib only.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "docs" / "parity.json"
OUT = ROOT / "docs" / "PARITY.md"

CLASSES = ("same", "must-match", "micronuts-only", "by-design", "open")
UNTESTED = "untested"
CITE_CODE = re.compile(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+:[A-Za-z0-9_./-]+:\d+(?:-\d+)?$")
CITE_ISSUE = re.compile(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+#\d+$")
CITE_TEST = re.compile(r"^[A-Za-z0-9_./-]+\.(?:py|rs)(?:::[A-Za-z0-9_]+)+$")
REQUIRED = ("id", "capability", "nucula", "micronuts", "class", "evidence", "note", "reverified")


class RowError(ValueError):
    pass


def _check_citations(row: dict, side: str) -> list[str]:
    cites = row["evidence"].get(side)
    if not isinstance(cites, list) or not all(isinstance(c, str) for c in cites):
        raise RowError(f"{row.get('id')}: evidence.{side} must be a list of citations")
    for c in cites:
        if not (CITE_CODE.match(c) or CITE_ISSUE.match(c)):
            raise RowError(f"{row.get('id')}: bad citation on the {side} side: {c!r} "
                           "(want owner/repo:path:line[-end] or owner/repo#123)")
    return cites


def validate(data: dict) -> list[dict]:
    if data.get("schema") != 1:
        raise RowError("parity.json: schema must be 1")
    rows = data.get("rows")
    if not isinstance(rows, list) or not rows:
        raise RowError("parity.json: rows must be a non-empty list")
    seen: set[str] = set()
    for row in rows:
        missing = [k for k in REQUIRED if k not in row]
        if missing:
            raise RowError(f"{row.get('id')}: missing {missing}")
        rid = row["id"]
        if rid in seen:
            raise RowError(f"{rid}: duplicate id")
        seen.add(rid)
        if row["class"] not in CLASSES:
            raise RowError(f"{rid}: class {row['class']!r} is not one of {CLASSES}")
        for k in ("capability", "nucula", "micronuts", "note"):
            if not isinstance(row[k], str) or not row[k].strip():
                raise RowError(f"{rid}: {k} must be a non-empty string")
        nc = _check_citations(row, "nucula")
        if not nc and not (row["class"] == "micronuts-only" and row["evidence"].get("nucula_absence")):
            raise RowError(f"{rid}: no nucula citation (a micronuts-only row gives evidence.nucula_absence instead)")
        mu = _check_citations(row, "micronuts")
        if not mu and row["class"] in ("same", "micronuts-only"):
            raise RowError(f"{rid}: a {row['class']} row cites the micronuts side")
        if not mu and not row["evidence"].get("absence"):
            raise RowError(f"{rid}: no micronuts citation and no absence note (evidence.absence)")
        if row["class"] == "must-match":
            test = row.get("test", "")
            if not (test == UNTESTED or (isinstance(test, str) and CITE_TEST.match(test))):
                raise RowError(f"{rid}: a must-match row carries a test (path.rs::name) or '{UNTESTED}', "
                               f"got {test!r}")
        for g in row.get("golden", []):
            if not (ROOT / g).is_file():
                raise RowError(f"{rid}: golden file missing: {g}")
        rv = row["reverified"]
        if not (rv is None or (isinstance(rv, str) and re.match(r"^\d{4}-\d{2}-\d{2}$", rv))):
            raise RowError(f"{rid}: reverified must be null or a date")
    return rows


def _cell(text: str) -> str:
    return text.replace("|", "\\|").replace("\n", " ")


def render(data: dict, rows: list[dict]) -> str:
    counts = Counter(r["class"] for r in rows)
    legacy = Counter(r.get("legacy") or "-" for r in rows)
    rv = Counter("re-verified" if r["reverified"] else "not re-verified" for r in rows)
    head = data["header"]
    out = [f"# {head['title']}", "", "<!-- generated by tools/parity_overview.py from docs/parity.json; do not edit by hand -->", ""]
    out += head["contract"].rstrip("\n").split("\n")
    out += ["", "## Where the rows come from", ""]
    out += head["provenance"].rstrip("\n").split("\n")
    out += ["", f"Read on {head['read_on']}. The counts below are the tool's, never hand-kept: "
            f"`python3 tools/parity_overview.py --counts`.", ""]
    out += ["## Counts", "", "| class | rows | meaning |", "|---|---|---|"]
    meanings = {
        "same": "both have it",
        "must-match": "nucula has it, micronuts must; open",
        "micronuts-only": "extra in micronuts; allowed",
        "by-design": "no counterpart; the note says why",
        "open": "not yet determined",
    }
    for c in CLASSES:
        out.append(f"| `{c}` | **{counts.get(c, 0)}** | {meanings[c]} |")
    out.append(f"| **total** | **{len(rows)}** | |")
    carried = sum(v for k, v in legacy.items() if k != "-")
    out += ["", f"{carried} of the {len(rows)} rows are the 2026-10-15 matrix (`docs/PARITY-MATRIX.md`: "
            + ", ".join(f"{k} {v}" for k, v in sorted(legacy.items()) if k != "-")
            + f"); {legacy.get('-', 0)} are new, from the bench evidence of 2026-12-26/27 and from reading the code. "
            f"{rv['re-verified']} rows were re-read in the code on {head['read_on']}; {rv['not re-verified']} were not — "
            "their citations are the matrix's, taken from `docs/PARITY-MATRIX.md`, and say so in the note.", ""]
    out += ["## How to read a row", "",
            "- `nucula` and `micronuts` say what each side has, in one line. `untested` in the test column means "
            "exactly that: no test holds the row, whatever its class.",
            "- A `must-match` row is the work: the open issues are named in the note.",
            "- A `micronuts-only` row is allowed by the contract and is listed so that nucula's dogfooding can see it.",
            "- The golden transcripts under `tests/parity/golden/nucula/` are the nucula board's own words "
            "(`docs/parity-behaviour.md`).", ""]
    for group in data["groups"]:
        grows = [r for r in rows if r["group"] == group["id"]]
        if not grows:
            continue
        out += [f"## {group['title']}", "", group.get("intro", ""), "",
                "| capability | nucula (C firmware) | micronuts | class | evidence / test |",
                "|---|---|---|---|---|"]
        for r in grows:
            ev = "<br>".join(f"`{c}`" for c in r["evidence"]["nucula"]) + "<br>" + \
                 ("<br>".join(f"`{c}`" for c in r["evidence"]["micronuts"]) or f"_{r['evidence'].get('absence', '')}_")
            if r.get("test") == UNTESTED:
                test = f"**{UNTESTED}**"
            elif r.get("test"):
                test = f"`{r['test']}`"
            else:
                test = ""
            if r.get("golden"):
                test += ("<br>" if test else "") + "<br>".join(f"golden: `{g}`" for g in r["golden"])
            note = _cell(r["note"])
            if r.get("issue"):
                note += f" ({', '.join(r['issue'])})"
            if not r["reverified"]:
                note += " _[citations from the 2026-10-15 matrix, not re-read]_"
            elif r.get("reverified") != data["header"]["read_on"]:
                note += f" _[re-read {r['reverified']}]_"
            out.append(f"| {_cell(r['capability'])} | {_cell(r['nucula'])} | {_cell(r['micronuts'])} | "
                       f"`{r['class']}` | {ev}<br>{test}<br>{note} |")
        out.append("")
    return "\n".join(out).rstrip("\n") + "\n"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true", help="exit 1 if docs/PARITY.md is not what the data renders")
    ap.add_argument("--counts", action="store_true", help="print the per-class counts as JSON")
    args = ap.parse_args()
    try:
        data = json.loads(DATA.read_text())
        rows = validate(data)
    except (RowError, json.JSONDecodeError, KeyError) as e:
        print(f"parity: {e}", file=sys.stderr)
        return 2
    if args.counts:
        counts = Counter(r["class"] for r in rows)
        print(json.dumps({"total": len(rows), **{c: counts.get(c, 0) for c in CLASSES},
                          "must_match_tested": sum(1 for r in rows if r["class"] == "must-match" and r.get("test") != UNTESTED),
                          "reverified": sum(1 for r in rows if r["reverified"])}, indent=1))
        return 0
    text = render(data, rows)
    if args.check:
        current = OUT.read_text() if OUT.exists() else ""
        if current != text:
            print(f"parity: {OUT.relative_to(ROOT)} is stale; run python3 tools/parity_overview.py", file=sys.stderr)
            return 1
        print(f"parity: {OUT.relative_to(ROOT)} is current ({len(rows)} rows)")
        return 0
    OUT.write_text(text)
    print(f"parity: wrote {OUT.relative_to(ROOT)} ({len(rows)} rows)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
