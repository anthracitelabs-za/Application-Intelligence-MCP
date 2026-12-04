#!/usr/bin/env python3
"""Produces ledgerctl 1.1.0 from the 1.0.0 source.

The change is deliberately narrow and behavioural: amounts gain a third decimal
place, so behaviour 1 becomes "rejects more than three decimal places". Anything
an investigation asserted about two-place precision becomes stale — but only that,
so a revalidation must invalidate precisely the affected contract rather than
everything.

Kept as a patch rather than a second source tree so the diff is readable and the
two versions cannot drift apart in unrelated ways.

Usage:
    python3 1.1.0.patch.py <1.0.0 main.rs> <output main.rs>
"""

from __future__ import annotations

import sys

REPLACEMENTS = [
    # Version string.
    ('const USAGE: &str = "\\\nledgerctl 1.0.0',
     'const USAGE: &str = "\\\nledgerctl 1.1.0'),
    ('# ledgerctl 1.0.0', '# ledgerctl 1.1.0'),
    # Precision: three decimal places instead of two.
    ('    if fraction.len() > 2 {\n        return Err(format!(\n            "amount \'{text}\' has more than two decimal places"\n        ));',
     '    if fraction.len() > 3 {\n        return Err(format!(\n            "amount \'{text}\' has more than three decimal places"\n        ));'),
    # Fractional parsing gains the third place.
    ('''    let fraction: i64 = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().unwrap() * 10,
        _ => fraction.parse::<i64>().unwrap(),
    };
    let cents = whole
        .checked_mul(100)
        .and_then(|value| value.checked_add(fraction))''',
     '''    // 1.1.0: amounts carry thousandths. The internal unit stays "cents" in
    // name only; for clarity the third decimal is scaled to the same base.
    let fraction: i64 = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<i64>().unwrap() * 10,
        2 => fraction.parse::<i64>().unwrap(),
        _ => fraction.parse::<i64>().unwrap() / 10,
    };
    let cents = whole
        .checked_mul(100)
        .and_then(|value| value.checked_add(fraction))'''),
]


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    source = open(sys.argv[1], encoding="utf-8").read()
    for old, new in REPLACEMENTS:
        if old not in source:
            print(f"cannot patch: pattern not found:\n{old[:120]}", file=sys.stderr)
            return 1
        source = source.replace(old, new, 1)
    open(sys.argv[2], "w", encoding="utf-8").write(source)
    return 0


if __name__ == "__main__":
    sys.exit(main())
