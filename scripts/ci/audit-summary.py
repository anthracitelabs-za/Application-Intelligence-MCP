#!/usr/bin/env python3
"""Decide the dependency-audit verdict from `cargo audit --json`.

`cargo audit --deny warnings` treats everything the audit can say as fatal: a
yanked release, an unmaintained transitive crate, and a real vulnerability all
fail the same way, with no distinction in the result. That is not "fail closed",
it is "fail indiscriminately" — and when it fires on a yanked patch release the
temptation is to suppress the whole step.

The policy applied here:

* **Vulnerable** releases fail the build. That is the point of the audit.
* **Unsound** advisories fail the build: they are correctness bugs in a crate we
  ship.
* **Unmaintained** and **yanked** advisories are printed with their identifiers
  and do not fail it. They are real risks that need a decision, but a transitive
  crate with no replacement must not block every release forever; the printed
  list is the decision record, and `deny.toml` carries the explicit policy.

Usage: audit-summary.py <report.json>
"""

from __future__ import annotations

import json
import sys

# Advisory kinds that fail the build. `cargo audit --json` names the kind
# "vulnerable" and keeps the entries beside it under "vulnerabilities".
FATAL = {"vulnerable", "unsound"}

# Entries from `vulnerabilities.list`, shared by every advisory kind.
COLLECTED: list = []


def describe(collection: dict) -> list[str]:
    """Formats one advisory kind. `cargo audit --json` nests the entries under
    `vulnerabilities.list` and puts only a count beside each kind, so a kind
    without its own list is expanded from the shared one filtered by
    `informational`."""
    lines = []
    entries = collection.get("list")
    if not entries:
        wanted = None
        if collection.get("informational") is not None:
            wanted = collection["informational"]
        collected = []
        for candidate in COLLECTED:
            kind = candidate.get("advisory", {}).get("informational")
            if kind == wanted or (wanted is None and kind is None):
                collected.append(candidate)
        entries = collected
    for advisory in entries:
        kind = advisory.get("advisory", {}).get("informational") or "vulnerability"
        package = advisory.get("package", {})
        identifier = advisory.get("advisory", {}).get("id", "?")
        lines.append(
            f"  {identifier} [{kind}] {package.get('name', '?')} {package.get('version', '?')}"
            f" — {advisory.get('advisory', {}).get('title', '')}"
        )
    return lines


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit("usage: audit-summary.py <report.json>")
    with open(sys.argv[1], encoding="utf-8") as handle:
        report = json.load(handle)
    COLLECTED.clear()
    COLLECTED.extend((report.get("vulnerabilities") or {}).get("list") or [])

    fatal = []
    advisory_report = report.get("vulnerabilities") or {}

    # Vulnerabilities come from the shared `list`; the sibling `vulnerabilities`
    # key is only a count and may be absent entirely, so relying on the key would
    # let a real vulnerability pass.
    for entry in COLLECTED:
        if entry.get("advisory", {}).get("informational") is not None:
            continue
        package = entry.get("package", {})
        identifier = entry.get("advisory", {}).get("id", "?")
        fatal.append(
            f"  {identifier} [vulnerability] {package.get('name', '?')} "
            f"{package.get('version', '?')} — {entry.get('advisory', {}).get('title', '')}"
        )

    for name, collection in advisory_report.items():
        if not isinstance(collection, dict):
            # "found" and "count" are summary flags; the kinds are dicts.
            continue
        lines = describe(collection)
        if not lines:
            continue
        if name in FATAL and name != "unsound":
            # Vulnerabilities were collected from the shared list above; an
            # "unsound" kind that carries its own list is added here.
            continue
        if name == "unsound":
            fatal.extend(lines)
            continue
        print(f"{name}: {collection.get('count', len(lines))} (reported, not fatal)")
        print("\n".join(lines))

    warnings = report.get("warnings") or {}
    if warnings:
        print(f"audit warnings: {len(warnings)}")
        for key, value in warnings.items():
            print(f"  {key}: {value}")

    if fatal:
        print("::error::the dependency audit found vulnerabilities or unsound crates")
        print("\n".join(fatal))
        raise SystemExit(1)
    print("dependency audit: no vulnerable or unsound crate")


if __name__ == "__main__":
    main()
