#!/usr/bin/env python3
"""Every workspace of the tree that resolves `ur` gets it from the commit that bounds its
decoder (#183).

  python3 scripts/ur_patch_guard.py [--tree DIR]

`ur` 0.5.2, the latest release on crates.io, has a fountain decoder with no bounds: it takes
the numbers a part declares (the count of the fragments, the length of the message) and
allocates in proportion, so one QR frame of 111 characters asks for 34 GB (dspicher/ur-rs#262,
the table of #181). The bound is in the `master` of dspicher/ur-rs since 2026-12-17, as
`fcbb85df`, and in no release. A workspace gets that commit by a `[patch.crates-io]` block,
and a block is read from the root of its own workspace only: a workspace without one builds
the crate of the registry, and nothing else says so. This reads what each workspace commits,
and holds the two together:

  the lock:      where `ur` comes from, for every `ur` the lock resolves
  the manifest:  the block beside the lock, and only there

A workspace that resolves no `ur` passes. One fails when its lock takes `ur` from the
registry, or from another commit, or by a branch; when its lock names the commit and its
manifest has no block (the next build without `--locked` takes the registry, silently); when
its block sits in a manifest that is not the root of its workspace (it is read from nowhere);
and when it carries the block and resolves no `ur` (the block of a workspace that needs
none). Every workspace is held to the one constant `PINNED`, so that two of them cannot
disagree. A failure names the file to change, and the record of the sites: Amperstrand/ops#84.

The exit of the pin, a release on crates.io with `ur::fountain::Limits`: `BOUNDED_IN` names
that release and `PINNED` goes; the same reading then asks the opposite, `ur` from the
registry at that release or later in every lock, and no block left in any manifest.

What a workspace is here: a `Cargo.toml` with a `[workspace]` table, or with a `Cargo.lock`
beside it, under the tree; a directory named in `SKIP` is not looked into (the outputs of
builds, which hold copies of manifests). A root with no lock beside it fails, unless it has
neither a package nor a member (nothing to resolve): where its `ur` would come from is in no
committed file. A package that no workspace of the tree claims and that commits no lock is
named, and is not judged: what it resolves is in no file to read.

The same file is in Amperstrand/specte-rs, as `tools/ur_patch_guard.py` (#487 there).

Exit 0 when every workspace passes, 1 when one differs, 2 when a file could not be read.
Reads only. Needs a Python with `tomllib` (3.11).
"""
from __future__ import annotations

import argparse
import os
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# The commit of dspicher/ur-rs that every workspace resolving `ur` pins, and where it is.
PINNED = {"git": "https://github.com/dspicher/ur-rs.git", "rev": "fcbb85df53b2949502bdfef6e3d4cf7c439cfce4"}
# The first release on crates.io with the limits of the decoder: None while no release has
# them, which is why the pin holds; from the day one has, its version, and PINNED goes.
BOUNDED_IN: str | None = None

RECORD = "Amperstrand/ops#84"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
SKIP = (".git", "target", "node_modules", ".venv", "dist", "__pycache__")
UNREADABLE = (tomllib.TOMLDecodeError, OSError, UnicodeDecodeError)


def load(path: Path) -> dict:
    """What tomllib reads in a file; {} for a file that is not there."""
    return tomllib.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}


def flat(error: BaseException) -> str:
    """An error in one line."""
    return " ".join(str(error).split())[:200] or type(error).__name__


def pinned_source() -> str:
    """How a lock names the commit: the source of a git dependency at a rev."""
    return f"git+{PINNED['git']}?rev={PINNED['rev']}#{PINNED['rev']}"


def shown(source) -> str:
    """A source of a lock as one line says it; a crate of the tree has none."""
    return str(source) if source is not None else "the tree (no source)"


def short(pin: dict) -> str:
    """What a block names, as a line says it: the first eight of a commit, or its branch, or
    its tag, or nothing."""
    value = str(pin.get("rev") or pin.get("branch") or pin.get("tag") or "nothing")
    return value[:8] if len(value) == 40 else value


def ur_patches(manifest: dict) -> list[dict]:
    """The entries of `[patch.crates-io]` that patch `ur`, as cargo reads them: one table keyed
    by the names of the crates (`ur = { .. }`), or a list of tables that each name theirs."""
    patched = manifest.get("patch", {}).get("crates-io", [])
    if isinstance(patched, dict):
        return [dict(value, name=name) for name, value in patched.items() if name == "ur"]
    return [entry for entry in patched if entry.get("name") == "ur"]


def at_least(version: str, floor: str) -> bool:
    """Whether a version is `floor` or later, by the numbers of its release (what follows a
    `-` or a `+` is not looked at)."""
    def numbers(text: str) -> tuple[int, ...]:
        core = text.split("+")[0].split("-")[0]
        return tuple(int(part) for part in core.split(".") if part.isdigit())
    return numbers(version) >= numbers(floor)


def is_root(path: Path, manifest: dict) -> bool:
    """Whether a manifest is the root of a workspace: it says `[workspace]`, or a lock is
    beside it (a package that is a workspace of its own writes its lock there)."""
    return "workspace" in manifest or path.with_name("Cargo.lock").is_file()


def manifests(tree: Path) -> list[tuple[Path, dict]]:
    """Every `Cargo.toml` under the tree with what it says, outside the directories of SKIP,
    a directory before what is under it."""
    found = []
    for dirpath, dirnames, filenames in os.walk(tree):
        dirnames[:] = sorted(name for name in dirnames if name not in SKIP)
        if "Cargo.toml" in filenames:
            path = Path(dirpath) / "Cargo.toml"
            found.append((path, load(path)))
    return found


def judge(pre: str, manifest: dict, lock: dict) -> list[str]:
    """What differs in one workspace (`pre` stands before the names of its files: the
    directory of its root from the tree, and nothing for the root of the tree): nothing, or
    one line per difference, each naming the file to change."""
    entries = [package for package in lock.get("package", []) if package.get("name") == "ur"]
    patches = ur_patches(manifest)
    differs = []
    if BOUNDED_IN is not None:
        for package in entries:
            if package.get("source") != REGISTRY:
                differs.append(f"{pre}Cargo.lock: ur comes from {shown(package.get('source'))}, and the pin "
                               f"is over: crates.io has the limits since {BOUNDED_IN} ({RECORD})")
            elif not at_least(package.get("version", ""), BOUNDED_IN):
                differs.append(f"{pre}Cargo.lock: ur {package.get('version')} is older than {BOUNDED_IN}, "
                               f"the first release with the limits ({RECORD})")
        if patches:
            differs.append(f"{pre}Cargo.toml: the block goes: crates.io has the limits since "
                           f"{BOUNDED_IN} ({RECORD})")
        return differs
    for package in entries:
        if package.get("source") != pinned_source():
            differs.append(f"{pre}Cargo.lock: ur comes from {shown(package.get('source'))}, not from "
                           f"{PINNED['rev'][:8]} of dspicher/ur-rs: pin it in {pre}Cargo.toml ({RECORD})")
    if entries and not patches and all(package.get("source") == pinned_source() for package in entries):
        differs.append(f"{pre}Cargo.toml: the lock names the commit and no block holds it: the next "
                       f"build without --locked takes the registry ({RECORD})")
    for patch in patches:
        if (patch.get("git") != PINNED["git"] or patch.get("rev") != PINNED["rev"]
                or "branch" in patch or "tag" in patch):
            differs.append(f"{pre}Cargo.toml: the block pins {short(patch)} of {patch.get('git')}, not "
                           f"{PINNED['rev'][:8]} of dspicher/ur-rs ({RECORD})")
    if len(patches) > 1:
        differs.append(f"{pre}Cargo.toml: {len(patches)} blocks patch ur")
    if not entries and patches:
        differs.append(f"{pre}Cargo.toml: the block is here and this workspace resolves no ur: it "
                       f"belongs where ur is resolved ({RECORD})")
    return differs


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Every workspace that resolves ur gets it from the commit "
                                                 "that bounds its decoder.")
    parser.add_argument("--tree", type=Path, default=ROOT, help="the tree read (default: this one)")
    args = parser.parse_args(argv)
    tree = args.tree.resolve()
    lines: list[str] = []          # one line per workspace that passes, and one per package not read
    differs: list[str] = []
    unreadable: list[str] = []
    roots = with_ur = 0
    try:
        found = manifests(tree)
    except UNREADABLE as error:
        print(f"ur_patch_guard: UNREADABLE: {flat(error)}")
        return 2
    claimed = [path.parent for path, manifest in found if "workspace" in manifest]   # what a workspace covers
    for path, manifest in found:
        where = path.parent.relative_to(tree).as_posix()   # "." for the root of the tree
        pre = "" if where == "." else where + "/"           # what stands before a file of the workspace
        if not is_root(path, manifest):
            if ur_patches(manifest):   # read from the root of a workspace only
                differs.append(f"{pre}Cargo.toml: a block for ur is read from the root of its workspace "
                               f"only, and this is not one ({RECORD})")
            elif ("package" in manifest and not path.with_name("Cargo.lock").is_file()
                  and not any(parent in claimed for parent in path.parents)):
                lines.append(f"ur {where}: not read (a package no workspace of the tree claims, and no lock)")
            continue
        roots += 1
        lock_path = path.with_name("Cargo.lock")
        if not lock_path.is_file():
            if manifest.get("package") or manifest.get("workspace", {}).get("members"):
                differs.append(f"{pre}Cargo.lock: none is committed, and nothing else says where its ur "
                               f"would come from ({RECORD})")
            else:
                lines.append(f"ur {where}: nothing to resolve (no package, no member)")
            continue
        try:
            lock = load(lock_path)
        except UNREADABLE as error:
            unreadable.append(f"{pre}Cargo.lock: {flat(error)}")
            continue
        found_differs = judge(pre, manifest, lock)
        differs.extend(found_differs)
        entries = [package for package in lock.get("package", []) if package.get("name") == "ur"]
        if not found_differs:
            with_ur += bool(entries)
            said = "none"
            if entries:
                said = (f"{entries[0].get('version')} from crates.io" if BOUNDED_IN is not None
                        else f"{PINNED['rev'][:8]} of dspicher/ur-rs, the block in Cargo.toml")
            lines.append(f"ur {where}: {said}")
    for line in differs:
        print(f"ur_patch_guard: DIFFERS: {line}")
    for line in lines:
        print(line)
    if unreadable:
        for line in unreadable:
            print(f"ur_patch_guard: UNREADABLE: {line}")
        print(f"ur_patch_guard: UNREADABLE ({len(unreadable)} file{'' if len(unreadable) == 1 else 's'})")
        return 2
    plural = lambda count, word: f"{count} {word}{'' if count == 1 else 's'}"  # noqa: E731
    if differs:
        print(f"ur_patch_guard: DIFFERS ({plural(len(differs), 'difference')} in {plural(roots, 'workspace')})")
        return 1
    print(f"ur_patch_guard: agree ({plural(roots, 'workspace')}, {with_ur} with ur)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
