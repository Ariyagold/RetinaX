#!/usr/bin/env python3
"""Detect storage layout changes between releases.

Soroban stores a `#[contracttype]` struct as a map keyed by field name, so
adding, removing, renaming or retyping a field makes entries written by the
previous release unreadable after an upgrade. This script records the layout of
every `#[contracttype]` struct and enum under `contracts/*/src` in
`contracts/storage_layout.json` and fails when the code no longer matches it.

  check [--base REF]      fail if the code differs from the lock file; with
                          --base, also fail if the lock file changed a layout
                          since REF without a migration (used in CI)
  update [--migration TYPE=PATH ...]
                          rewrite the lock file; every type whose layout
                          changed incompatibly must name a migration file
  show TYPE               print the recorded and current layout of one type

TYPE is `<contract>::<Name>`, e.g. `vision_records::VisionRecord`.

What needs a migration:
  * struct: any change to field names, order or types, or removing the type;
  * enum: removing, renaming, reordering or retyping a variant, or removing
    the type. Appending a new variant at the end keeps old data readable and
    needs no migration.
New types never need one.

A migration is a path to an existing file in the repository: the code that
moves old entries to the new layout (for example a `common::migration`
registration) or, when data can be dropped, a doc that says so. It is
recorded with the layout and the type's `version` is bumped.

Only the standard library is used.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Dict, List, Optional, Tuple

ROOT = Path(__file__).resolve().parent.parent
CONTRACTS = ROOT / "contracts"
LOCK = CONTRACTS / "storage_layout.json"
LOCK_REL = LOCK.relative_to(ROOT).as_posix()

ATTR_RE = re.compile(r"#\[\s*(?:soroban_sdk\s*::\s*)?contracttype\b[^\]]*\]")
ITEM_RE = re.compile(r"\b(struct|enum)\s+(\w+)\s*(<[^>{]*>)?\s*([{(;])")


def is_test_file(path: Path) -> bool:
    name = path.stem
    return (
        "tests" in path.parts
        or name == "test"
        or name.startswith("test_")
        or name.endswith("_test")
        or name.endswith("_tests")
    )


def strip_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.DOTALL)
    return re.sub(r"//[^\n]*", " ", text)


def split_top_level(body: str) -> List[str]:
    parts, depth, current = [], 0, []
    for ch in body:
        if ch in "<([{":
            depth += 1
        elif ch in ">)]}":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append("".join(current))
            current = []
        else:
            current.append(ch)
    parts.append("".join(current))
    return [" ".join(p.split()) for p in parts if p.strip()]


def drop_attributes(item: str) -> str:
    return re.sub(r"#\[[^\]]*\]", " ", item).strip()


def normalize_type(ty: str) -> str:
    ty = re.sub(r"\s+", "", ty)
    # `soroban_sdk::String` and `String` are the same stored type.
    return re.sub(r"\b(?:soroban_sdk|crate|self|super)::", "", ty)


def matching_close(text: str, start: int, open_ch: str, close_ch: str) -> int:
    depth = 0
    for i in range(start, len(text)):
        if text[i] == open_ch:
            depth += 1
        elif text[i] == close_ch:
            depth -= 1
            if depth == 0:
                return i
    raise ValueError("unbalanced delimiters")


def parse_struct(body: str, tuple_struct: bool) -> List[str]:
    fields = []
    for index, item in enumerate(split_top_level(body)):
        item = drop_attributes(item)
        item = re.sub(r"^pub(\([^)]*\))?\s+", "", item)
        if tuple_struct:
            fields.append(f"{index}: {normalize_type(item)}")
        else:
            name, _, ty = item.partition(":")
            fields.append(f"{name.strip()}: {normalize_type(ty)}")
    return fields


def parse_enum(body: str) -> List[str]:
    variants = []
    for item in split_top_level(body):
        item = drop_attributes(item)
        match = re.match(r"(\w+)\s*(.*)$", item, flags=re.DOTALL)
        if not match:
            continue
        name, rest = match.group(1), match.group(2).strip()
        if rest.startswith("="):
            variants.append(f"{name} = {rest[1:].strip()}")
        elif rest.startswith("("):
            variants.append(f"{name}({normalize_type(rest[1:-1])})")
        elif rest.startswith("{"):
            variants.append(f"{name}{{{','.join(parse_struct(rest[1:-1], False))}}}")
        else:
            variants.append(name)
    return variants


def collect() -> Dict[str, dict]:
    types: Dict[str, dict] = {}
    for crate in sorted(p for p in CONTRACTS.iterdir() if (p / "src").is_dir()):
        for rs in sorted((crate / "src").rglob("*.rs")):
            rel_in_crate = rs.relative_to(crate)
            if is_test_file(rel_in_crate):
                continue
            text = strip_comments(rs.read_text(encoding="utf-8"))
            for attr in ATTR_RE.finditer(text):
                item = ITEM_RE.search(text, attr.end())
                if not item or text[attr.end():item.start()].count(";") > 0:
                    continue
                kind, name, delim = item.group(1), item.group(2), item.group(4)
                if delim == ";":
                    layout: List[str] = []
                else:
                    close_ch = "}" if delim == "{" else ")"
                    end = matching_close(text, item.end() - 1, delim, close_ch)
                    body = text[item.end():end]
                    layout = parse_enum(body) if kind == "enum" else parse_struct(body, delim == "(")
                key = f"{crate.name}::{name}"
                if key in types:
                    key = f"{key}@{rs.relative_to(ROOT).as_posix()}"
                types[key] = {
                    "kind": kind,
                    "file": rs.relative_to(ROOT).as_posix(),
                    "layout": layout,
                }
    return types


def load_lock(text: Optional[str] = None) -> Dict[str, dict]:
    if text is None:
        if not LOCK.is_file():
            return {}
        text = LOCK.read_text(encoding="utf-8")
    return json.loads(text).get("types", {})


def write_lock(types: Dict[str, dict]) -> None:
    data = {
        "_comment": (
            "Storage layout of every #[contracttype] in contracts/*/src. "
            "Generated by scripts/check_storage_layout.py; see docs/runbook/upgrades.md."
        ),
        "types": {k: types[k] for k in sorted(types)},
    }
    LOCK.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def needs_migration(kind: str, old: List[str], new: Optional[List[str]]) -> bool:
    if new is None:
        return True  # type removed
    if old == new:
        return False
    if kind == "enum" and new[: len(old)] == old:
        return False  # variants appended at the end
    return True


def diff_lines(old: List[str], new: List[str]) -> List[str]:
    out = []
    for item in old:
        if item not in new:
            out.append(f"      - {item}")
    for item in new:
        if item not in old:
            out.append(f"      + {item}")
    if not out:
        out.append("      (same members, different order)")
    return out


def migration_exists(path: Optional[str]) -> bool:
    return bool(path) and (ROOT / path).is_file()


def compare(recorded: Dict[str, dict], current: Dict[str, dict]) -> Tuple[List[str], List[str], List[str]]:
    """Return (breaking, compatible, added) type keys."""
    breaking, compatible, added = [], [], []
    for key, entry in recorded.items():
        if entry.get("removed"):
            continue
        cur = current.get(key)
        if cur is None or cur["layout"] != entry["layout"] or cur["kind"] != entry["kind"]:
            if cur is not None and cur["kind"] != entry["kind"]:
                breaking.append(key)
            elif needs_migration(entry["kind"], entry["layout"], cur["layout"] if cur else None):
                breaking.append(key)
            else:
                compatible.append(key)
    for key in current:
        if key not in recorded or recorded[key].get("removed"):
            added.append(key)
    return breaking, compatible, added


def cmd_check(args: argparse.Namespace) -> int:
    recorded = load_lock()
    current = collect()
    failed = False

    if not recorded:
        print(f"error: {LOCK_REL} is missing. Run `python3 scripts/check_storage_layout.py update`.", file=sys.stderr)
        return 1

    breaking, compatible, added = compare(recorded, current)
    if breaking or compatible or added:
        failed = True
        print(f"error: storage layout differs from {LOCK_REL}:", file=sys.stderr)
        for key in breaking:
            entry, cur = recorded[key], current.get(key)
            what = "removed" if cur is None else "changed (needs a migration)"
            print(f"  {key} {what}", file=sys.stderr)
            if cur is not None:
                print("\n".join(diff_lines(entry["layout"], cur["layout"])), file=sys.stderr)
        for key in compatible:
            print(f"  {key} gained enum variants at the end (compatible)", file=sys.stderr)
        for key in added:
            print(f"  {key} is new", file=sys.stderr)
        hint = "  python3 scripts/check_storage_layout.py update"
        if breaking:
            hint += " " + " ".join(f"--migration {k}=<path>" for k in breaking)
        print(f"\nIf the change is intended, record it with:\n{hint}\n"
              "and commit the lock file. See docs/runbook/upgrades.md.", file=sys.stderr)

    for key, entry in recorded.items():
        mig = entry.get("migration")
        if mig and not migration_exists(mig):
            failed = True
            print(f"error: {key} names migration {mig!r}, which does not exist", file=sys.stderr)

    if args.base:
        try:
            base_text = subprocess.run(
                ["git", "show", f"{args.base}:{LOCK_REL}"],
                cwd=ROOT, check=True, capture_output=True, text=True,
            ).stdout
        except subprocess.CalledProcessError:
            print(f"note: {LOCK_REL} does not exist at {args.base}; skipping base comparison")
            base_text = None
        if base_text is not None:
            base = load_lock(base_text)
            for key, old in base.items():
                if old.get("removed"):
                    continue
                new = recorded.get(key)
                new_layout = None if new is None or new.get("removed") else new["layout"]
                if new is not None and new.get("kind") != old["kind"]:
                    new_layout = None
                if not needs_migration(old["kind"], old["layout"], new_layout):
                    continue
                if new is None:
                    failed = True
                    print(f"error: {key} was dropped from {LOCK_REL} since {args.base}; "
                          "mark it removed with a migration instead", file=sys.stderr)
                    continue
                ok = (
                    new.get("version", 1) > old.get("version", 1)
                    and new.get("migration")
                    and new.get("migration") != old.get("migration")
                    and migration_exists(new.get("migration"))
                )
                if not ok:
                    failed = True
                    print(f"error: {key} changed layout since {args.base} without a new migration", file=sys.stderr)

    if failed:
        return 1
    print(f"Storage layout matches {LOCK_REL} ({len(current)} types).")
    return 0


def parse_migrations(values: List[str]) -> Dict[str, str]:
    out = {}
    for value in values:
        key, sep, path = value.partition("=")
        if not sep or not key or not path:
            raise SystemExit(f"error: --migration expects TYPE=PATH, got {value!r}")
        out[key] = path
    return out


def cmd_update(args: argparse.Namespace) -> int:
    recorded = load_lock()
    current = collect()
    migrations = parse_migrations(args.migration)
    breaking, _, _ = compare(recorded, current)

    missing = [k for k in breaking if k not in migrations]
    if missing:
        print("error: these types changed in a way that makes stored data unreadable:", file=sys.stderr)
        for key in missing:
            print(f"  {key}", file=sys.stderr)
        print("Pass --migration TYPE=PATH for each (see docs/runbook/upgrades.md).", file=sys.stderr)
        return 1
    for key, path in migrations.items():
        if key not in breaking:
            print(f"error: --migration given for {key}, which has no breaking change", file=sys.stderr)
            return 1
        if not migration_exists(path):
            print(f"error: migration file {path!r} for {key} does not exist", file=sys.stderr)
            return 1

    new: Dict[str, dict] = {}
    for key, cur in current.items():
        old = recorded.get(key)
        entry = {"kind": cur["kind"], "file": cur["file"], "layout": cur["layout"], "version": 1}
        if old and not old.get("removed"):
            entry["version"] = old.get("version", 1)
            if old.get("migration"):
                entry["migration"] = old["migration"]
        if key in migrations:
            entry["version"] = (old or {}).get("version", 1) + 1
            entry["migration"] = migrations[key]
        new[key] = entry
    for key, old in recorded.items():
        if key in current:
            continue
        if old.get("removed"):
            new[key] = old
        else:
            new[key] = {
                "kind": old["kind"], "file": old["file"], "layout": old["layout"],
                "version": old.get("version", 1) + 1, "removed": True, "migration": migrations[key],
            }

    write_lock(new)
    print(f"Wrote {LOCK_REL} ({len(current)} types).")
    return 0


def cmd_show(args: argparse.Namespace) -> int:
    recorded = load_lock().get(args.type)
    current = collect().get(args.type)
    if not recorded and not current:
        print(f"error: unknown type {args.type!r}", file=sys.stderr)
        return 1
    print(json.dumps({"recorded": recorded, "current": current}, indent=2))
    return 0


def main(argv: Optional[List[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    check = sub.add_parser("check", help="compare the code with the lock file")
    check.add_argument("--base", help="git ref of the previous release or target branch")
    check.set_defaults(func=cmd_check)
    update = sub.add_parser("update", help="rewrite the lock file")
    update.add_argument("--migration", action="append", default=[], metavar="TYPE=PATH")
    update.set_defaults(func=cmd_update)
    show = sub.add_parser("show", help="print one type's layout")
    show.add_argument("type")
    show.set_defaults(func=cmd_show)
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
