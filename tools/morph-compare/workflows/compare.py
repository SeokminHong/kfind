from __future__ import annotations

import argparse
import csv
import json
import statistics
import sys
from pathlib import Path

ENVIRONMENT_KEYS = (
    "platform",
    "machine",
    "cpu",
    "memory",
    "logical_cpu_count",
    "filesystem_block_bytes",
    "clock",
    "os_file_cache",
    "threads",
)
FIELDS = ["tp", "fp", "fn", "tn", "precision", "recall", "f1", "f2", "f3", "fnr", "fpr"]
TIMINGS = (
    "first_query_ns",
    "query_median_ns",
    "query_p95_ns",
    "prepared_median_ns",
    "peak_rss_bytes",
    "process_total_ns",
)
PARITY_GROUPS = [
    ("literal-scan", "literal-regex", "literal-trigram"),
    ("kiwi-scan", "kiwi-postings", "kiwi-sqlite"),
]


def row_key(row):
    dataset = row["dataset"]
    return (
        dataset["name"],
        dataset["input_sha256"],
        dataset["pattern"],
        row["adapter"],
        row["semantics"],
        tuple(row["unsupported_query_ids"]),
    )


def quality_delta(before, after):
    if before is None or after is None:
        return {}
    return {
        panel: {
            field: after[panel][field] - before[panel][field]
            for field in FIELDS
            if after[panel][field] is not None and before[panel][field] is not None
        }
        for panel in ("raw", "contract_adjusted")
    }


def compare(before, after):
    left = {row_key(row): row for row in before["rows"]}
    right = {row_key(row): row for row in after["rows"]}
    compatible = all(
        before["environment"][field] == after["environment"][field]
        for field in ENVIRONMENT_KEYS
    )
    rows = []
    for key in sorted(left.keys() & right.keys()):
        a, b = left[key], right[key]
        if "version" not in a or "version" not in b:
            continue
        timing = {}
        same_schedule = a["schedule_sha256"] == b["schedule_sha256"]
        for name in TIMINGS if compatible and same_schedule else ():
            old, new = a[name], b[name]
            if not old or not new or old["median"] == 0 or old["n"] != new["n"]:
                continue
            low, high = old.get("median_bootstrap_95", [old["min"], old["max"]])
            new_low, new_high = new.get("median_bootstrap_95", [new["min"], new["max"]])
            timing[name] = {
                "delta_percent": 100 * (new["median"] / old["median"] - 1),
                "intervals_disjoint": new_low > high or new_high < low,
            }
        rows.append(
            {
                "key": key,
                "old_version": a["version"],
                "new_version": b["version"],
                "same_hits": a["hit_digest"] == b["hit_digest"],
                "quality_delta": quality_delta(a["quality"], b["quality"]),
                "timing": timing,
            }
        )
    return {
        "compatible_hardware": compatible,
        "rows": rows,
        "only_before": sorted(left.keys() - right.keys()),
        "only_after": sorted(right.keys() - left.keys()),
    }


def crossover(delta):
    counts = sorted(delta, key=int)
    return next(
        (
            int(count)
            for offset, count in enumerate(counts)
            if all(delta[later] <= 0 for later in counts[offset:])
        ),
        None,
    )


def incremental_prefix(raw_dir, row, counts):
    values = {count: [] for count in counts}
    for observation in row["observations"][1:]:
        run = json.loads((raw_dir / observation).read_bytes())
        if run["status"] != "ok":
            continue
        index_setup = sum(
            value
            for stage, value in run["stages_ns"].items()
            if stage.startswith("index_") and stage != "index_reopen_schema"
        )
        costs = [sample["total_ns"] for sample in run["samples"]]
        for count in counts:
            values[count].append(index_setup + sum(costs[: int(count)]))
    return {count: statistics.median(samples) for count, samples in values.items()}


def index_pairs(rows, raw_dir=None):
    by_workload = {}
    for row in rows:
        if "hit_digest" not in row:
            continue
        name, digest, pattern, adapter, _, unsupported = row_key(row)
        by_workload.setdefault((name, digest, pattern, unsupported), {})[adapter] = row
    for key, workload in by_workload.items():
        for group in PARITY_GROUPS:
            reference = workload.get(group[0])
            if reference is None:
                continue
            for alternate in group[1:]:
                row = workload.get(alternate)
                if (
                    row is None
                    or row["schedule_sha256"] != reference["schedule_sha256"]
                ):
                    continue
                counts = sorted(
                    reference["prefix_ns"].keys() & row["prefix_ns"].keys(), key=int
                )
                delta = {
                    count: row["prefix_ns"][count]["median"]
                    - reference["prefix_ns"][count]["median"]
                    for count in counts
                }
                comparison = {
                    "dataset": key[0],
                    "pattern": key[2],
                    "reference": group[0],
                    "adapter": alternate,
                    "same_hits": row["hit_digest"] == reference["hit_digest"],
                    "first_sustained_observed_crossover_query_count": crossover(delta),
                    "prefix_delta_ns": delta,
                }
                if raw_dir and key[2] != "fixture":
                    original = incremental_prefix(raw_dir, reference, counts)
                    changed = incremental_prefix(raw_dir, row, counts)
                    incremental = {
                        count: changed[count] - original[count] for count in counts
                    }
                    comparison["incremental_prefix_delta_ns"] = incremental
                    comparison["incremental_crossover_query_count"] = crossover(
                        incremental
                    )
                yield comparison


def frontiers(rows):
    groups = {}
    for row in rows:
        if row.get("quality") is None or row["quality"]["raw"]["recall"] is None:
            continue
        name, digest, pattern, _, semantics, unsupported = row_key(row)
        groups.setdefault((name, digest, pattern, semantics, unsupported), []).append(
            row
        )
    for key, group in groups.items():
        if len(group) < 2:
            continue
        points = [
            (
                row["adapter"],
                row["query_median_ns"]["median"],
                row["quality"]["raw"]["recall"],
            )
            for row in group
        ]
        yield {
            "dataset": key[0],
            "semantics": key[3],
            "unsupported_query_ids": key[4],
            "raw_recall_latency_frontier": [
                name
                for name, time, recall in points
                if not any(
                    t <= time and r >= recall and (t < time or r > recall)
                    for _, t, r in points
                )
            ],
        }


def write_csv(rows, output):
    columns = [
        "cohort",
        "revision",
        "dataset",
        "pattern",
        "bytes",
        "documents",
        "adapter",
        "language",
        "semantics",
        "version",
        "unsupported",
        *TIMINGS,
        *[
            f"{panel}_{field}"
            for panel in ("raw", "contract_adjusted")
            for field in FIELDS
        ],
    ]
    writer = csv.DictWriter(output, columns, lineterminator="\n")
    writer.writeheader()
    for row in rows:
        quality = row.get("quality")
        version = row.get("version")
        result = {
            "cohort": row.get("cohort"),
            "revision": row.get("revision"),
            "dataset": row["dataset"]["name"],
            "pattern": row["dataset"]["pattern"],
            "bytes": row["dataset"]["bytes"],
            "documents": row["dataset"]["documents"],
            "adapter": row["adapter"],
            "language": row["language"],
            "semantics": row["semantics"],
            "unsupported": len(row["unsupported_query_ids"]),
            "version": json.dumps(version) if isinstance(version, dict) else version,
            **{field: row.get(field, {}).get("median") for field in TIMINGS},
        }
        if quality:
            result.update(
                {
                    f"{panel}_{field}": quality[panel][field]
                    for panel in ("raw", "contract_adjusted")
                    for field in FIELDS
                }
            )
        writer.writerow(result)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("report", type=Path)
    parser.add_argument("--baseline", type=Path)
    parser.add_argument("--csv", type=Path)
    args = parser.parse_args()
    report = json.loads(args.report.read_bytes())
    raw_dir = args.report.parent / "raw"
    result = {
        "index_parity": list(
            index_pairs(report["rows"], raw_dir if raw_dir.is_dir() else None)
        ),
        "frontiers": list(frontiers(report["rows"])),
    }
    if args.baseline:
        baseline = json.loads(args.baseline.read_bytes())
        if baseline["schema_version"] != report["schema_version"]:
            parser.error("reports use different schema versions")
        result["comparison"] = compare(baseline, report)
    if args.csv:
        with args.csv.open("w", encoding="utf-8", newline="") as output:
            write_csv(
                (
                    {**row, "revision": report["environment"]["revision"]}
                    for row in report["rows"]
                ),
                output,
            )
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return int(any(not row["same_hits"] for row in result["index_parity"]))


if __name__ == "__main__":
    sys.exit(main())
