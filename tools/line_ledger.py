#!/usr/bin/env python3
"""line_ledger - where work stands in this repository, written once.

Ported from Amperstrand/specter-diy, tools/line_ledger.py at 3767a1f
(2026-12-26), behaviour unchanged; that repository is MIT (its LICENSE).
The tests beside it, tools/test_line_ledger.py, are ported from the same
place. How this repository uses it: docs/coordination/README.md.

Three inputs, none typed twice:

- docs/coordination/lines.json: the lines (the branches that carry work) and
  their dispositions, and the decisions taken or waiting. Hand-written.
- docs/coordination/prs/<head-branch>.json: one file per open pull request,
  carried by that pull request: its role and one line about it. Hand-written.
- The open pull requests as GitHub has them: numbers, branches, checks. Read.

From all three it writes docs/coordination/LEDGER.md: the lines, the decisions
and every open pull request in one place.

    python3 tools/line_ledger.py render     rewrite LEDGER.md, print the flags
                                            (--head <branch>: as once that pull request lands)
    python3 tools/line_ledger.py check      exit 1 on what should stop a merge
    python3 tools/line_ledger.py --json     the same reading as JSON

check judges, on a pull_request event, that pull request alone: it has a
registration file, and the line it stands on resolves and is not superseded.
One pull request needs no file: one that changes nothing under docs/ but
coordination/ - the ledger itself, registered by what it is. With --head
<branch> it judges the pull request with that head. On every run it judges the
registry itself.

Needs the gh CLI, authenticated, and nothing else outside the standard library.
"""

import argparse
import datetime
import json
import os
import subprocess
import sys
import urllib.parse

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
COORD = os.path.join(ROOT, "docs", "coordination")
LEDGER = os.path.join(COORD, "LEDGER.md")

LINE_ROLES = ("base", "frozen", "superseded", "legacy")
PR_ROLES = ("topic", "bundle", "fix", "promotion", "legacy", "tooling")
# The states a check can end in, as GitHub spells them, lower case.
RED = ("failure", "error", "cancelled", "timed_out")
DONE = ("success", "skipped", "neutral")

REGISTRATION_HINT = ('add docs/coordination/prs/<head-branch>.json with '
                     '{"role": "topic", "about": "one line"} - see docs/coordination/README.md')
# As GitHub names the directory in a pull request's list of files.
COORD_PREFIX = "docs/coordination/"


def ledger_only(files):
    """Whether a pull request changes nothing outside docs/coordination/: the ledger itself.
    It is registered by what it is - it cannot carry work on a line -, so it needs no file.
    Files unknown is not a pass."""
    return bool(files) and all(f.startswith(COORD_PREFIX) for f in files)


# --- the registry, as written -------------------------------------------------

def read_registry(coord=COORD):
    """lines.json and every registration file, keyed by the head branch they name."""
    with open(os.path.join(coord, "lines.json")) as f:
        registry = json.load(f)
    registrations = {}
    pr_dir = os.path.join(coord, "prs")
    for folder, _, names in os.walk(pr_dir):
        for name in sorted(names):
            if name.endswith(".json"):
                path = os.path.join(folder, name)
                key = os.path.relpath(path, pr_dir)[:-5].replace(os.sep, "/")
                with open(path) as f:
                    registrations[key] = json.load(f)
    return registry, registrations


def registry_problems(registry, registrations):
    """What is wrong with the hand-written half. Empty when it is right."""
    problems = []
    lines = registry.get("lines") or []
    if not lines:
        problems.append("lines.json names no line")
    bases = [l for l in lines if l.get("role") == "base"]
    if len(bases) != 1:
        problems.append("lines.json must name exactly one line with the role base, names %d"
                        % len(bases))
    branches = set(line.get("branch") for line in lines)
    for line in lines:
        branch = line.get("branch")
        if not branch:
            problems.append("a line without a branch")
            continue
        if line.get("role") not in LINE_ROLES:
            problems.append("line %s: role %r is not one of %s" % (branch, line.get("role"), LINE_ROLES))
        if line.get("role") == "superseded" and line.get("superseded_by") not in branches:
            problems.append("line %s: superseded, but superseded_by names no registered line" % branch)
    if len(set(l.get("branch") for l in lines)) != len(lines):
        problems.append("a line is named twice")
    for decision in registry.get("decisions") or []:
        did = decision.get("id", "?")
        if not decision.get("question"):
            problems.append("decision %s has no question" % did)
        if decision.get("state") not in ("open", "decided"):
            problems.append("decision %s: state %r is neither open nor decided" % (did, decision.get("state")))
        if decision.get("state") == "decided" and not decision.get("answer"):
            problems.append("decision %s is decided without an answer" % did)
    for branch, entry in registrations.items():
        if entry.get("role") not in PR_ROLES:
            problems.append("registration %s.json: role %r is not one of %s"
                            % (branch, entry.get("role"), PR_ROLES))
        if not entry.get("about"):
            problems.append("registration %s.json has no about" % branch)
        if entry.get("line") and entry["line"] not in branches:
            problems.append("registration %s.json names a line that is not registered: %s"
                            % (branch, entry["line"]))
    return problems


# --- the reading, as computed -------------------------------------------------

def resolve_line(base, by_branch, head_to_pr):
    """The registered line a pull request stands on: its base branch, or the base
    of the pull request whose head branch is its base, and so on. None when the
    chain ends anywhere else or goes round."""
    seen = set()
    while base not in by_branch:
        if base in seen or base not in head_to_pr:
            return None
        seen.add(base)
        base = head_to_pr[base]["baseRefName"]
    return base


def checks_state(rollup):
    """green, red, pending or none: the worst state of the checks of a pull request."""
    latest = {}
    for check in rollup or []:
        name = check.get("name") or check.get("context") or "?"
        latest[name] = (check.get("conclusion") or check.get("state") or check.get("status") or "").upper()
    if not latest:
        return "none"
    if any(state.lower() in RED for state in latest.values()):
        return "red"
    if all(state.lower() in DONE for state in latest.values()):
        return "green"
    return "pending"


def collect(registry, registrations, open_prs, tips):
    """One row per open pull request, and the flags anything raises. Pure: nothing
    is read here."""
    by_branch = {line["branch"]: line for line in registry["lines"]}
    head_to_pr = {}
    for pr in open_prs:
        head_to_pr.setdefault(pr["headRefName"], pr)
    rows = []
    for pr in sorted(open_prs, key=lambda p: p["number"]):
        entry = registrations.get(pr["headRefName"])
        line = (entry or {}).get("line") or resolve_line(pr["baseRefName"], by_branch, head_to_pr)
        files = [f["path"] for f in pr.get("files") or [] if f.get("path")]
        rows.append({
            "number": pr["number"], "head": pr["headRefName"], "base": pr["baseRefName"],
            "title": pr.get("title", ""), "draft": bool(pr.get("isDraft")),
            "checks": checks_state(pr.get("statusCheckRollup")),
            "registered": entry is not None,
            "ledger_only": entry is None and ledger_only(files), "files": files,
            "role": (entry or {}).get("role"),
            "about": (entry or {}).get("about", ""),
            "line": line, "line_role": by_branch[line]["role"] if line else None,
        })
    flags = {"unregistered": [], "no_line": [], "superseded_line": [], "parked": [],
             "stale_registration": [], "branch_missing": []}
    for row in rows:
        if not row["registered"] and not row["ledger_only"]:
            flags["unregistered"].append(row["number"])
        if not row["line"]:
            flags["no_line"].append(row["number"])
        elif row["line_role"] == "superseded":
            flags["superseded_line"].append(row["number"])
        elif row["line_role"] in ("frozen", "legacy"):
            flags["parked"].append(row["number"])
    open_heads = set(head_to_pr)
    for branch in sorted(registrations):
        if branch not in open_heads:
            flags["stale_registration"].append(branch)
    lines = []
    for line in registry["lines"]:
        row = dict(line)
        row["open_prs"] = sum(1 for r in rows if r["line"] == line["branch"])
        tip = tips.get(line["branch"])
        row["tip"] = tip["sha"][:7] if tip else ""
        row["tip_at"] = (tip["date"] or "")[:10] if tip else ""
        if tip is None:
            flags["branch_missing"].append(line["branch"])
        lines.append(row)
    return {"repo": registry["repo"], "lines": lines, "decisions": registry.get("decisions") or [],
            "prs": rows, "flags": flags}


def after_landing(snap, head):
    """The reading as it will be once the pull request with this head has landed: that pull
    request is not in it. For a pull request that changes the ledger alone, which carries the
    file that describes the state without it. Nothing else is guessed: what else closes with
    it is GitHub's to say, and the next render shows it."""
    row = next((r for r in snap["prs"] if r["head"] == head), None)
    if row is None:
        return snap
    out = dict(snap)
    out["prs"] = [r for r in snap["prs"] if r is not row]
    out["lines"] = [dict(line, open_prs=line["open_prs"] - 1) if line["branch"] == row["line"] else line
                    for line in snap["lines"]]
    out["flags"] = {name: [n for n in numbers if n != row["number"]]
                    for name, numbers in snap["flags"].items()}
    return out


def snapshot(registry, registrations):
    """The reading as GitHub has it now."""
    repo = registry["repo"]
    fields = "number,headRefName,baseRefName,isDraft,title,statusCheckRollup,files"
    open_prs = gh_json("pr", "list", "-R", repo, "--state", "open", "--limit", "300", "--json", fields)
    tips = {}
    for line in registry["lines"]:
        quoted = urllib.parse.quote(line["branch"], safe="")
        branch = gh_json("api", "repos/%s/branches/%s" % (repo, quoted), must=False)
        commit = (branch or {}).get("commit") or {}
        when = commit.get("commit") or {}
        tips[line["branch"]] = (None if not commit else {
            "sha": commit.get("sha", ""),
            "date": (when.get("committer") or when.get("author") or {}).get("date", "")})
    snap = collect(registry, registrations, open_prs, tips)
    snap["read_at"] = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M UTC")
    return snap


def gh_json(*args, must=True):
    process = subprocess.run(["gh"] + list(args), capture_output=True, text=True)
    if process.returncode != 0:
        if not must:
            return None
        sys.exit("gh %s failed: %s" % (" ".join(args[:3]), (process.stderr or process.stdout).strip()[:300]))
    return json.loads(process.stdout)


# --- what comes out -----------------------------------------------------------

def render(snap):
    base = [l for l in snap["lines"] if l["role"] == "base"]
    out = ["# The line ledger",
           "",
           "generated %s by tools/line_ledger.py from lines.json, prs/ and GitHub (DO NOT EDIT)" % snap["read_at"],
           ""]
    out.append("The base line is %s. New work is built on it and nowhere else." %
               (", ".join("`%s`" % l["branch"] for l in base) or "not named"))
    out += ["", "## The lines", "",
            "| branch | role | tip | last commit | open PRs | note |", "|---|---|---|---|---|---|"]
    for line in snap["lines"]:
        note = line.get("note", "")
        if line.get("superseded_by"):
            note = (note + " " if note else "") + "Superseded by `%s`." % line["superseded_by"]
        out.append("| `%s` | %s | %s | %s | %d | %s |" % (
            line["branch"], line["role"], line["tip"] or "missing", line["tip_at"], line["open_prs"], note))
    out += ["", "## Decisions", "", "| id | state | question | answer |", "|---|---|---|---|"]
    for decision in snap["decisions"]:
        out.append("| %s | %s%s | %s | %s |" % (
            decision.get("id", ""), decision.get("state", ""),
            (" " + decision["decided"]) if decision.get("decided") else "",
            decision.get("question", ""), decision.get("answer", "")))
    out += ["", "## Open pull requests (%d)" % len(snap["prs"]), "",
            "| PR | head | base | stands on | role | checks | title |", "|---|---|---|---|---|---|---|"]
    for row in sorted(snap["prs"], key=lambda r: (r["line"] or "~", r["number"])):
        out.append("| #%d | `%s` | `%s` | %s | %s | %s | %s |" % (
            row["number"], row["head"], row["base"],
            ("`%s` (%s)" % (row["line"], row["line_role"])) if row["line"] else "no registered line",
            (row["role"] or ("ledger" if row["ledger_only"] else "unregistered"))
            + (", draft" if row["draft"] else ""), row["checks"], row["title"]))
    out += ["", "## Flags", ""]
    said = False
    for name, numbers in sorted(snap["flags"].items()):
        if not numbers:
            continue
        said = True
        shown = ["#%d" % n if isinstance(n, int) else "`%s`" % n for n in numbers]
        out.append("- **%s** (%d): %s" % (name, len(numbers), ", ".join(shown)))
    if not said:
        out.append("None.")
    out.append("")
    return "\n".join(out)


def flag_lines(snap):
    shown = []
    for name, numbers in sorted(snap["flags"].items()):
        if numbers:
            shown.append("%s: %s" % (name, ", ".join(
                "#%d" % n if isinstance(n, int) else "`%s`" % n for n in numbers)))
    return shown


def judge(snap, registry, registrations, head):
    """What should stop the pull request with this head branch. Empty when nothing."""
    row = next((r for r in snap["prs"] if r["head"] == head), None)
    if row is None:
        return ["no open pull request has the head branch %s" % head]
    problems = []
    if not row["registered"] and row["ledger_only"]:
        pass    # the ledger itself: registered by what it is
    elif not row["registered"]:
        problems.append("pull request #%d (%s -> %s) has no registration file: %s"
                        % (row["number"], head, row["base"], REGISTRATION_HINT))
    if not row["line"]:
        problems.append("pull request #%d stands on no registered line (%s -> %s): name one in its "
                        "registration file or base it on a registered line" % (row["number"], head, row["base"]))
    elif row["line_role"] == "superseded":
        problems.append("pull request #%d stands on the superseded line %s" % (row["number"], row["line"]))
    return problems


def main(argv=None):
    parser = argparse.ArgumentParser(description="where work stands in this repository, written once")
    parser.add_argument("command", nargs="?", default="render", choices=("render", "check"))
    parser.add_argument("--json", action="store_true", help="print the reading as JSON instead")
    parser.add_argument("--head", help="judge the pull request with this head branch (check)")
    parser.add_argument("--out", help="write LEDGER.md here instead of docs/coordination/LEDGER.md")
    args = parser.parse_args(argv)

    registry, registrations = read_registry()
    problems = registry_problems(registry, registrations)
    snap = snapshot(registry, registrations)
    snap["registry_problems"] = problems

    if args.json:
        json.dump(snap, sys.stdout, indent=1, sort_keys=True)
        print()
        return 1 if problems else 0

    if args.command == "render":
        text = render(after_landing(snap, args.head) if args.head else snap)
        with open(args.out or LEDGER, "w") as f:
            f.write(text)
        print(text)
        return 1 if problems else 0

    head = args.head
    if head is None and os.environ.get("GITHUB_EVENT_PATH"):
        with open(os.environ["GITHUB_EVENT_PATH"]) as f:
            event = json.load(f)
        if "pull_request" in event:
            head = event["pull_request"]["head"]["ref"]
    if head:
        problems += judge(snap, registry, registrations, head)
        row = next((r for r in snap["prs"] if r["head"] == head), None)
        if row and row["ledger_only"]:
            print("pull request #%d changes %s alone: it is registered by what it is, and needs no file"
                  % (row["number"], COORD_PREFIX))
    for problem in problems:
        print("PROBLEM: " + problem)
    flags = flag_lines(snap)
    print("the base line: %s" % ", ".join("`%s`" % l["branch"] for l in snap["lines"] if l["role"] == "base"))
    print("open pull requests: %d; flags: %s" % (len(snap["prs"]), "; ".join(flags) or "none"))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
