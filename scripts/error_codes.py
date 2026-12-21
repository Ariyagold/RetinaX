#!/usr/bin/env python3
"""Contract error codes: generate the reference table, check it, decode a code.

`Error(Contract, #23)` means something different in every contract. This script
reads every `#[contracterror]` enum under `contracts/*/src` and

  generate              rewrites the generated block of docs/error-codes.md
  check                 exits 1 if docs/error-codes.md is out of date (used in CI)
  decode CONTRACT CODE  prints what CODE means in CONTRACT

Examples:
  python3 scripts/error_codes.py decode treasury 24
  python3 scripts/error_codes.py decode vision_records "Error(Contract, #3)"
  python3 scripts/error_codes.py check

CONTRACT is the directory name under contracts/ (e.g. `state_channel`) or the
Cargo package name (e.g. `retinax-state-channel`). When the contract depends on
the `common` crate, matching `CommonError` codes are listed too, because those
contracts can return either enum. A contract with no enum of its own (such as
`state_channel`) is decoded against `CommonError` alone.

Only the standard library is used, so it runs anywhere Python 3.8+ is present.
"""

from __future__ import annotations

import argparse
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Dict, List, Optional

ROOT = Path(__file__).resolve().parent.parent
CONTRACTS = ROOT / "contracts"
DOC = ROOT / "docs" / "error-codes.md"

BEGIN = "<!-- BEGIN GENERATED ERROR CODES: run `python3 scripts/error_codes.py generate` -->"
END = "<!-- END GENERATED ERROR CODES -->"

# The enum in the `common` crate that other contracts return directly.
SHARED_ENUM = "CommonError"

ATTR_RE = re.compile(r"#\[\s*(?:soroban_sdk\s*::\s*)?contracterror\s*\]")
ENUM_RE = re.compile(r"\benum\s+(\w+)\s*\{")
VARIANT_RE = re.compile(r"^\s*(\w+)\s*=\s*(\d+)\s*,?\s*(?://\s*(.*))?$")
DOC_RE = re.compile(r"^\s*///\s?(.*)$")
PACKAGE_RE = re.compile(r'^\s*name\s*=\s*"([^"]+)"', re.MULTILINE)


@dataclass
class Variant:
    name: str
    code: int
    doc: str


@dataclass
class ErrorEnum:
    contract: str
    name: str
    path: Path
    variants: List[Variant] = field(default_factory=list)
    unparsed: List[str] = field(default_factory=list)


def is_test_file(path: Path) -> bool:
    name = path.stem
    return (
        "tests" in path.parts
        or name == "test"
        or name.startswith("test_")
        or name.endswith("_test")
        or name.endswith("_tests")
    )


def first_sentence(text: str) -> str:
    text = " ".join(text.split())
    match = re.match(r"(.+?[.!?])(\s|$)", text)
    sentence = match.group(1) if match else text
    return sentence.replace("|", "\\|")


def parse_file(contract: str, path: Path) -> List[ErrorEnum]:
    lines = path.read_text(encoding="utf-8").splitlines()
    enums: List[ErrorEnum] = []
    i = 0
    while i < len(lines):
        if not ATTR_RE.search(lines[i]) or lines[i].lstrip().startswith("//"):
            i += 1
            continue
        # The enum follows within a few attribute / doc lines.
        j = i + 1
        enum_match = None
        while j < len(lines) and j <= i + 12:
            enum_match = ENUM_RE.search(lines[j])
            if enum_match:
                break
            j += 1
        if not enum_match:
            i += 1
            continue
        err = ErrorEnum(contract=contract, name=enum_match.group(1), path=path)
        pending_doc: List[str] = []
        k = j + 1
        while k < len(lines) and not lines[k].strip().startswith("}"):
            line = lines[k]
            doc = DOC_RE.match(line)
            if doc:
                pending_doc.append(doc.group(1))
            elif line.strip().startswith("#[") or not line.strip():
                pass
            elif line.strip().startswith("//"):
                pending_doc = []
            else:
                var = VARIANT_RE.match(line)
                if var:
                    text = " ".join(pending_doc) or (var.group(3) or "")
                    err.variants.append(Variant(var.group(1), int(var.group(2)), first_sentence(text)))
                else:
                    err.unparsed.append(f"line {k + 1}: {line.strip()}")
                pending_doc = []
            k += 1
        enums.append(err)
        i = k
    return enums


def collect() -> Dict[str, List[ErrorEnum]]:
    by_contract: Dict[str, List[ErrorEnum]] = {}
    for crate in sorted(p for p in CONTRACTS.iterdir() if (p / "src").is_dir()):
        found: List[ErrorEnum] = []
        for rs in sorted((crate / "src").rglob("*.rs")):
            if is_test_file(rs.relative_to(crate)):
                continue
            found.extend(parse_file(crate.name, rs))
        if found:
            by_contract[crate.name] = found
    return by_contract


def package_aliases() -> Dict[str, str]:
    """Map Cargo package names to contract directory names."""
    aliases: Dict[str, str] = {}
    for crate in CONTRACTS.iterdir():
        manifest = crate / "Cargo.toml"
        if manifest.is_file():
            match = PACKAGE_RE.search(manifest.read_text(encoding="utf-8"))
            if match:
                aliases[match.group(1)] = crate.name
                aliases[match.group(1).replace("-", "_")] = crate.name
    return aliases


def uses_common(contract: str) -> bool:
    manifest = CONTRACTS / contract / "Cargo.toml"
    if contract == "common" or not manifest.is_file():
        return False
    return re.search(r'path\s*=\s*"\.\./common"', manifest.read_text(encoding="utf-8")) is not None


def problems(by_contract: Dict[str, List[ErrorEnum]]) -> List[str]:
    issues = []
    for enums in by_contract.values():
        for err in enums:
            if not err.variants:
                issues.append(f"{err.path.relative_to(ROOT)}: enum {err.name} has no `Name = code` variants")
            for line in err.unparsed:
                issues.append(
                    f"{err.path.relative_to(ROOT)}: {err.name} {line} is not `Name = code,`"
                )
            seen: Dict[int, str] = {}
            for v in err.variants:
                if v.code in seen:
                    issues.append(
                        f"{err.path.relative_to(ROOT)}: {err.name}::{v.name} reuses code {v.code} "
                        f"(already {err.name}::{seen[v.code]})"
                    )
                seen[v.code] = v.name
    return issues


def render(by_contract: Dict[str, List[ErrorEnum]]) -> str:
    out = [BEGIN, ""]
    total = sum(len(e.variants) for enums in by_contract.values() for e in enums)
    out.append(
        f"{total} codes in {sum(len(v) for v in by_contract.values())} enums across "
        f"{len(by_contract)} crates. Generated from the `#[contracterror]` enums in "
        "`contracts/*/src`; do not edit by hand."
    )
    out.append("")
    for contract, enums in by_contract.items():
        out.append(f"### `{contract}`")
        out.append("")
        if uses_common(contract):
            out.append("Can also return shared `CommonError` codes (see `common`).")
            out.append("")
        for err in enums:
            rel = err.path.relative_to(ROOT).as_posix()
            out.append(f"`{err.name}` ([{rel}](../{rel}))")
            out.append("")
            out.append("| Code | Variant | Meaning |")
            out.append("|---:|---|---|")
            for v in sorted(err.variants, key=lambda v: v.code):
                out.append(f"| {v.code} | `{v.name}` | {v.doc} |")
            out.append("")
    out.append(END)
    return "\n".join(out)


def replace_block(doc: str, block: str) -> str:
    if BEGIN in doc and END in doc:
        start = doc.index(BEGIN)
        end = doc.index(END) + len(END)
        return doc[:start] + block + doc[end:]
    return doc.rstrip("\n") + "\n\n## All Contract Error Codes\n\n" + block + "\n"


def cmd_generate(_: argparse.Namespace) -> int:
    by_contract = collect()
    for issue in problems(by_contract):
        print(f"warning: {issue}", file=sys.stderr)
    new = replace_block(DOC.read_text(encoding="utf-8"), render(by_contract))
    DOC.write_text(new, encoding="utf-8")
    print(f"Updated {DOC.relative_to(ROOT)}")
    return 0


def cmd_check(_: argparse.Namespace) -> int:
    by_contract = collect()
    issues = problems(by_contract)
    for issue in issues:
        print(f"error: {issue}", file=sys.stderr)
    current = DOC.read_text(encoding="utf-8")
    expected = replace_block(current, render(by_contract))
    if current != expected:
        print(
            f"error: {DOC.relative_to(ROOT)} is out of date with the #[contracterror] enums.\n"
            "Run `python3 scripts/error_codes.py generate` and commit the result.",
            file=sys.stderr,
        )
        return 1
    if issues:
        return 1
    print(f"{DOC.relative_to(ROOT)} is up to date.")
    return 0


def parse_code(raw: str) -> Optional[int]:
    match = re.search(r"#?\s*(\d+)\s*\)?\s*$", raw.strip())
    return int(match.group(1)) if match else None


def cmd_decode(args: argparse.Namespace) -> int:
    by_contract = collect()
    contract = package_aliases().get(args.contract, args.contract)
    code = parse_code(args.code)
    if code is None:
        print(f"error: cannot read an error code from {args.code!r}", file=sys.stderr)
        return 2
    if contract not in by_contract and not uses_common(contract):
        known = ", ".join(sorted(by_contract))
        print(f"error: no #[contracterror] enum found for {args.contract!r}. Known: {known}", file=sys.stderr)
        return 2

    sources = [(contract, e) for e in by_contract.get(contract, [])]
    if uses_common(contract):
        sources += [("common", e) for e in by_contract.get("common", []) if e.name == SHARED_ENUM]

    hits = [(src, e, v) for src, e in sources for v in e.variants if v.code == code]
    if not hits:
        print(f"{contract}: code {code} is not defined by any error enum it uses.")
        return 1
    for src, err, var in hits:
        origin = "" if src == contract else " (shared)"
        meaning = f": {var.doc}" if var.doc else ""
        print(f"{contract} #{code} -> {err.name}::{var.name}{origin}{meaning}")
        print(f"    defined in {err.path.relative_to(ROOT).as_posix()}")
    return 0


def main(argv: Optional[List[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("generate", help="rewrite the generated block of docs/error-codes.md").set_defaults(func=cmd_generate)
    sub.add_parser("check", help="fail if docs/error-codes.md is out of date").set_defaults(func=cmd_check)
    dec = sub.add_parser("decode", help="explain an error code for a contract")
    dec.add_argument("contract", help="contract directory or package name, e.g. treasury")
    dec.add_argument("code", help='numeric code, "#23" or "Error(Contract, #23)"')
    dec.set_defaults(func=cmd_decode)
    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
