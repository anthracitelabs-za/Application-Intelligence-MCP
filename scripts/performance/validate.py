#!/usr/bin/env python3
"""Validate the synthetic benchmark output and bind it to its source revision.

This validates measurement structure only. It cannot grant acceptance or certify a
candidate; the benchmark itself explicitly labels its generated data as non-acceptance.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import platform
import re
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

EXPECTED_SIZES = (10_000, 20_000, 30_000)
MEASUREMENTS = (
    "ingest_ms",
    "traversal_ms",
    "search_ms",
    "coverage_ms",
    "validate_ms",
    "revalidate_ms",
    "export_ms",
    "database_bytes",
    "artifact_bytes",
    "export_bytes",
)
REVISION = re.compile(r"^[0-9a-f]{40}$")


def validate_report(report: Any) -> list[dict[str, Any]]:
    if not isinstance(report, dict) or report.get("schema") != "application-intelligence/benchmark@1":
        raise ValueError("unsupported benchmark report schema")
    if report.get("kind") != "synthetic characterisation":
        raise ValueError("report is not identified as synthetic characterisation")
    if not isinstance(report.get("not_acceptance"), str) or not report["not_acceptance"].strip():
        raise ValueError("report must state that synthetic results are not acceptance")
    if report.get("seed") != 2709438686:
        raise ValueError("unexpected seed; this profile requires the pinned workload")

    environment = report.get("environment")
    if not isinstance(environment, dict) or environment.get("profile") != "release":
        raise ValueError("profile must include release-build environment metadata")
    if not all(isinstance(environment.get(key), str) and environment[key] for key in ("os", "arch")):
        raise ValueError("profile must identify its operating system and architecture")

    results = report.get("results")
    if not isinstance(results, list) or tuple(
        item.get("records") if isinstance(item, dict) else None for item in results
    ) != EXPECTED_SIZES:
        raise ValueError(f"expected exactly the deterministic sizes {EXPECTED_SIZES}")

    for row in results:
        for name in ("relationships", *MEASUREMENTS):
            value = row.get(name)
            if isinstance(value, bool) or not isinstance(value, (int, float)):
                raise ValueError(f"{name} must be numeric")
            if not math.isfinite(value) or value < 0:
                raise ValueError(f"{name} must be finite and non-negative")
        if row["relationships"] <= 0:
            raise ValueError("the generated workload must contain relationships")
        for name in ("database_bytes", "artifact_bytes", "export_bytes"):
            if row[name] <= 0:
                raise ValueError(f"{name} must be positive")
    return results


def bind_provenance(report_path: Path, revision: str, results: list[dict[str, Any]]) -> dict[str, Any]:
    if not REVISION.fullmatch(revision):
        raise ValueError("revision must be a full 40-character Git commit SHA")
    return {
        "schema": "application-intelligence/synthetic-performance-provenance@1",
        "revision": revision,
        "report_sha256": hashlib.sha256(report_path.read_bytes()).hexdigest(),
        "record_sizes": [row["records"] for row in results],
        "seed": 2709438686,
        "measured_at_utc": datetime.now(timezone.utc).isoformat(),
        "runner_platform": platform.platform(),
        "python": platform.python_version(),
        "acceptance": False,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--provenance", required=True, type=Path)
    args = parser.parse_args()
    try:
        report = json.loads(args.report.read_text(encoding="utf-8"))
        results = validate_report(report)
        provenance = bind_provenance(args.report, args.revision, results)
        args.provenance.write_text(json.dumps(provenance, indent=2) + "\n", encoding="utf-8")
    except (OSError, json.JSONDecodeError, ValueError) as error:
        message = f"invalid synthetic performance report: {error}"
        print(f"::error title=Performance profile validation::{message}", file=sys.stderr)
        summary_path = os.environ.get("GITHUB_STEP_SUMMARY")
        if summary_path:
            with Path(summary_path).open("a", encoding="utf-8") as summary:
                summary.write(f"## Synthetic performance profile validation failed\n\n{message}\n")
        return 1
    print(f"validated sizes {provenance['record_sizes']} at {args.revision}")
    print(f"report sha256: {provenance['report_sha256']}")
    print("synthetic performance evidence only; not acceptance")
    for row in results:
        measurements = " ".join(
            [
                f"{name}={row[name]:.3f}" if name.endswith("_ms") else f"{name}={row[name]}"
                for name in ("relationships", *MEASUREMENTS)
            ]
        )
        print(f"::notice title=Synthetic performance {row['records']}::{measurements}")
    summary_path = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary_path:
        rows = [
            "| Records | Relationships | Ingest ms | Traversal ms | Search ms | Coverage ms | Validate ms | Revalidate ms | Export ms | DB bytes |",
            "|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|",
        ]
        rows.extend(
            "| {records} | {relationships} | {ingest_ms:.2f} | {traversal_ms:.2f} | "
            "{search_ms:.2f} | {coverage_ms:.2f} | {validate_ms:.2f} | "
            "{revalidate_ms:.2f} | {export_ms:.2f} | {database_bytes} |".format(**row)
            for row in results
        )
        with Path(summary_path).open("a", encoding="utf-8") as summary:
            lines = [
                "## Synthetic performance profile",
                "",
                f"Revision: `{args.revision}`",
                f"Report SHA-256: `{provenance['report_sha256']}`",
                "",
                "Synthetic characterization only; not acceptance.",
                "",
                *rows,
            ]
            summary.write("\n".join(lines) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
