# Coordination: where each thing is tracked

One repository, one base line, one place to read before opening a branch.
The progress thread is the roadmap issue, #196.

The rules of `AGENTS.md` stand: this ledger says where work stands, not what
is allowed.

| What | Where | Written by |
|---|---|---|
| The lines, their roles, the decisions | `docs/coordination/lines.json` | hand |
| Each pull request's role and one line about it | `docs/coordination/prs/<head-branch>.json`, carried by that pull request | hand |
| Where everything stands now | `docs/coordination/LEDGER.md` | `python3 tools/line_ledger.py render` |
| Landings, changes of line, decisions | comments on the roadmap issue, #196 | hand |

`LEDGER.md` is generated: never type in it. What it says about pull requests
comes from GitHub when the tool runs. Ops reads that file from a checkout of
this repository and shows it as a row of the owner's dashboard
(`Amperstrand/amperstrand-ops`, `fleet_registry.py`); it files nothing here.

## Before you open a branch

1. Read `LEDGER.md`. If the thing you are about to do is already open, add to
   that branch instead of opening another.
2. Branch from the base line, or from the topic you extend. Not from a line
   marked `frozen` or `legacy`.
3. Open the pull request with its registration file. The `line-ledger` job in
   CI (in `.github/workflows/rust-ci.yml`) fails without one, and says so;
   `python3 tools/line_ledger.py check --head <branch>` is the same check.
   One kind of pull request needs no file: one that changes nothing outside
   this directory. The ledger itself is registered by what it is, and the
   check asks only which line it stands on. That is also how a stale file goes:
   the next change to the ledger removes it.
4. If the work needs a new line: stop. It takes the owner's word, and the line
   is written into `lines.json` in the same session.
5. When your change moves what `LEDGER.md` says, run `render` and commit it
   with the change. A bundle that lands topics removes their registration
   files; a file whose pull request is gone is reported as stale. When the
   pull request changes the ledger alone, render with `--head <branch>`: the
   file then says the state once that pull request has landed, and does not
   list it.

## A registration file

`docs/coordination/prs/<head-branch>.json`, the head branch spelled as a path
(`feat/line-ledger` is `prs/feat/line-ledger.json`):

```json
{"role": "topic", "about": "one line about what the pull request does"}
```

| role | a pull request that |
|---|---|
| `topic` | does one thing on the base line, or extends one topic |
| `bundle` | merges topics, so that they are tested together |
| `fix` | fixes something already open |
| `promotion` | moves a line onto another line |
| `legacy` | was opened before this ledger existed; parked until a decision names it |
| `tooling` | changes how the work is tracked or built, not what the product does |

The line a pull request stands on is found from its base branch, and from the
pull request whose head branch that is, and so on, until a registered line
comes up. Add `"line": "<branch>"` only when that does not say it.

## A line

In `lines.json`, one entry per branch that carries work:

| role | meaning |
|---|---|
| `base` | the one line new work is built on. Exactly one. |
| `frozen` | kept as a reference; no new work. Pull requests on it are parked, and said so. |
| `superseded` | replaced by the line in `superseded_by`. A pull request on it fails the check. |
| `legacy` | an older line. No new work. Pull requests on it are parked, and said so. |

As written on 2026-12-26, from `git ls-remote --heads origin`: the base line
is `main`, the default branch. One other branch is on origin, `tbmg-sidecar`,
registered `frozen`; what becomes of it is decision D1 on #196. No line is
`superseded` or `legacy`.

## What the check fails on

For the pull request it runs on, and nothing else:

- no registration file;
- a base branch chain that ends in no registered line;
- a line that is `superseded`.

On every run, the registry itself: exactly one `base`, valid roles, a
`superseded` line that names where it went, decisions with a question and a
state.

Other pull requests are reported, not failed: unregistered, on no line, on a
`superseded` line, parked, and registration files whose pull request is gone.
