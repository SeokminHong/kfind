from __future__ import annotations

import argparse
import csv
import gzip
import io
import json
import statistics
from pathlib import Path

from charts import draw_charts, median

from compare import compare, frontiers, index_pairs, row_key, write_csv
from run import ROOT, atomic_json
from analysis import process_summary


def load(path):
    return json.loads(path.read_bytes())


def safely_printable(value):
    if isinstance(value, str):
        return value.replace(str(ROOT), "${REPO}").replace(str(Path.home()), "${HOME}")
    if isinstance(value, dict):
        return {key: safely_printable(item) for key, item in value.items()}
    if isinstance(value, list):
        return [safely_printable(item) for item in value]
    return value


def archive_runs(output, cohorts, paths):
    with output.open("wb") as destination, gzip.GzipFile(
        mode="wb", fileobj=destination, mtime=0, filename=""
    ) as compressed:
        with io.TextIOWrapper(compressed, encoding="utf-8") as stream:
            for label, cohort in sorted(cohorts.items()):
                names = {name for row in cohort["rows"] for name in row["observations"]}
                for name in sorted(names):
                    data = load(paths[label].parent / "raw" / name)
                    stream.write(
                        json.dumps(
                            {
                                "cohort": label,
                                "observation": name,
                                **safely_printable(data),
                            },
                            ensure_ascii=False,
                            separators=(",", ":"),
                        )
                    )
                    stream.write("\n")


def sqlite_runs(path):
    measurements = []
    grouped = {}
    for log in sorted(path.glob("*.jsonl")):
        if log.name == "artifacts.jsonl":
            continue
        count, lines, run, variant = log.stem.split("-")
        measurements.append(
            {
                "rows": int(count),
                "lines_per_document": int(lines),
                "iteration": int(run),
                "variant": variant,
                "process_stats": log.with_suffix(".time").read_text(),
                "samples": [json.loads(line) for line in log.read_text().splitlines()],
            }
        )
        if int(run) > 0:
            grouped.setdefault((int(count), int(lines), variant), []).append(
                measurements[-1]
            )
    summaries = []
    for (count, lines, variant), runs in sorted(grouped.items()):
        storage = [entry["samples"][-1] for entry in runs]
        queries = {}
        for run in runs:
            per_process = {}
            for sample in run["samples"][:-1]:
                key = sample["category"], sample["iteration"] == 0
                per_process.setdefault(key, []).append(sample)
            for key, samples in per_process.items():
                queries.setdefault(key, []).append(
                    (
                        statistics.median(item["searchNs"] for item in samples),
                        samples[0]["candidateDocuments"],
                        samples[0]["matchedDocuments"],
                    )
                )
        summaries.append(
            {
                "rows": count,
                "lines_per_document": lines,
                "variant": variant,
                "input_bytes": storage[0]["inputBytes"],
                "database_bytes": storage[0]["databaseBytes"],
                "sqlite": storage[0]["sqlite"],
                "storage_stages_ns": {
                    key: process_summary([sample[key] for sample in storage])
                    for key in (
                        "buildNs",
                        "initializationNs",
                        "insertNs",
                        "updateNs",
                        "deleteNs",
                        "rebuildNs",
                    )
                },
                "queries": [
                    {
                        "category": category,
                        "first": first,
                        "search_ns": process_summary([item[0] for item in samples]),
                        "candidate_documents": samples[0][1],
                        "matched_documents": samples[0][2],
                    }
                    for (category, first), samples in sorted(queries.items())
                ],
            }
        )
    return {
        "environment": (path / "environment.txt").read_text(),
        "observations": measurements,
        "summaries": summaries,
    }


def quality_tables(report):
    lines = [
        "# 고정 평가군의 검색 결과",
        "",
        "TP/FP/FN/TN과 precision/recall/F1은 원문 위치를 포함한 질의 단위입니다.",
        "지연은 프로세스별 질의 시간의 p50과 p95를 구한 뒤의 중앙값입니다.",
        "원시 표본과 전체 품사·오류별 수치는 [report.json](report.json)에 있습니다.",
    ]

    def quality(panel):
        counts = "/".join(str(panel[field]) for field in ("tp", "fp", "fn", "tn"))
        scores = "/".join(
            f"{100 * panel[field]:.2f}" if panel[field] is not None else "—"
            for field in ("precision", "recall", "f1")
        )
        return f"{counts} · {scores}"

    fixture_names = dict.fromkeys(row["dataset"]["name"] for row in report["rows"])
    for name in fixture_names:
        rows = [
            row
            for row in report["rows"]
            if row["dataset"]["name"] == name and row.get("quality")
        ]
        if not rows:
            continue
        lines.extend(
            [
                "",
                f"## {name}",
                "",
                f"입력 질의 {rows[0]['dataset']['queries']:,}건.",
                "",
                "| 구성 | Raw TP/FP/FN/TN · P/R/F1 (%) | 보정 TP/FP/FN/TN · P/R/F1 (%) | 검토 / 미지원 | p50 / p95 (µs) | RSS (MiB) |",
                "| --- | --- | --- | ---: | ---: | ---: |",
            ]
        )
        for row in rows:
            p50, p95 = [
                median(row, field) for field in ("query_median_ns", "query_p95_ns")
            ]
            rss = median(row, "peak_rss_bytes")
            stats = " / ".join(
                f"{val / 1000:.2f}" if val is not None else "—" for val in (p50, p95)
            )
            mem = f"{rss / 1024**2:.2f}" if rss is not None else "—"
            review = row["quality"]["reviewed_cases"]
            unsupported = len(row["unsupported_query_ids"])
            lines.append(
                f"| {row['adapter']} | {quality(row['quality']['raw'])} | "
                f"{quality(row['quality']['contract_adjusted'])} | {review} / {unsupported} | {stats} | {mem} |"
            )
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    for name in ("quality", "corpus", "repeat", "build", "browser", "ripgrep"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--legacy", type=Path)
    parser.add_argument("--scale", type=Path)
    parser.add_argument("--normalization", type=Path)
    parser.add_argument("--wasm-runtime", type=Path)
    parser.add_argument("--upstream-quality", type=Path)
    parser.add_argument("--upstream-build", type=Path)
    parser.add_argument("--official-morphology", type=Path)
    parser.add_argument("--strict-gold", type=Path)
    parser.add_argument("--reviewed-gold", type=Path)
    parser.add_argument("--container-legacy", type=Path)
    parser.add_argument("--sqlite-concurrency", type=Path)
    parser.add_argument("--profile", type=Path)
    parser.add_argument("--sqlite", type=Path)
    parser.add_argument("--wiki", type=Path)
    args = parser.parse_args()
    out = args.output
    out.mkdir(parents=True, exist_ok=True)
    labels = ["quality", "corpus", "repeat"] + [
        name
        for name in (
            "legacy",
            "scale",
            "normalization",
            "wasm_runtime",
            "upstream_quality",
        )
        if getattr(args, name)
    ]
    paths = {name: getattr(args, name) for name in labels}
    cohorts = {name: load(path) for name, path in paths.items()}
    build, browser, ripgrep = (
        load(getattr(args, name)) for name in ("build", "browser", "ripgrep")
    )
    published_build = build
    if args.upstream_build:
        updated = load(args.upstream_build)
        by_profile = {(row["target"], row["profile"]): row for row in updated["rows"]}
        published_build = {
            **build,
            "updated_profile_environment": updated["environment"],
            "rows": [
                by_profile.get((row["target"], row["profile"]), row)
                for row in build["rows"]
            ],
        }
    published_quality = cohorts["quality"]
    if args.upstream_quality:
        updated = cohorts["upstream_quality"]
        by_configuration = {row_key(row): row for row in updated["rows"]}
        published_quality = {
            **published_quality,
            "environment": updated["environment"],
            "rows": [
                by_configuration.get(row_key(row), row)
                for row in published_quality["rows"]
            ],
        }
    rows = [
        {**row, "cohort": label, "revision": cohort["environment"]["revision"]}
        for label, cohort in cohorts.items()
        for row in cohort["rows"]
    ]
    parity = [
        {"cohort": label, **pair}
        for label, cohort in cohorts.items()
        for pair in index_pairs(cohort["rows"], paths[label].parent / "raw")
    ]
    if any(not row["same_hits"] for row in parity):
        parser.error("index and scan results differ")
    report = {
        "schema_version": 1,
        "cohorts": cohorts,
        "build": published_build,
        "browser": browser,
        "ripgrep": ripgrep,
        "index_parity": parity,
        "frontiers": list(frontiers(published_quality["rows"])),
    }
    if args.upstream_build:
        report["build_baseline"] = build
    if args.upstream_quality:
        report["upstream_comparison"] = compare(
            cohorts["quality"], cohorts["upstream_quality"]
        )
    if args.official_morphology:
        import shutil

        with args.official_morphology.open("rb") as source, (
            out / "official-morphology.json.gz"
        ).open("wb") as destination:
            with gzip.GzipFile(
                mode="wb", fileobj=destination, filename="", mtime=0
            ) as compressed:
                shutil.copyfileobj(source, compressed)
    if args.container_legacy:
        atomic_json(
            out / "container-legacy.json", safely_printable(load(args.container_legacy))
        )
    for name in ("strict_gold", "reviewed_gold"):
        if path := getattr(args, name):
            with (out / f"{name.replace('_', '-')}.log.gz").open("wb") as destination:
                with gzip.GzipFile(
                    mode="wb", fileobj=destination, filename="", mtime=0
                ) as compressed:
                    compressed.write(safely_printable(path.read_text()).encode())
    if args.sqlite_concurrency:
        path = args.sqlite_concurrency
        runs = {
            item.stem: [json.loads(line) for line in item.read_text().splitlines()]
            for label in ("read", "mixed")
            for item in sorted(path.glob(f"{label}-*.jsonl"))
        }
        atomic_json(
            out / "sqlite-concurrency.json",
            safely_printable(
                {
                    "build": load(path / "build.json"),
                    "checksums": (path / "environment.txt").read_text(),
                    "runs": runs,
                }
            ),
        )
    if args.profile:
        report["profile"] = load(args.profile)
        trace = args.profile.with_name("stacks.txt")
        with (out / "native-stacks.txt.gz").open("wb") as result:
            with gzip.GzipFile(
                mode="wb", fileobj=result, filename="", mtime=0
            ) as compressed:
                compressed.write(safely_printable(trace.read_text()).encode())
        for name in ("reference", "profiled"):
            atomic_json(
                out / f"native-{name}.json",
                safely_printable(load(args.profile.with_name(f"{name}.json"))),
            )
    if args.wiki:
        report["wiki_source"] = load(args.wiki)
    if args.sqlite:
        atomic_json(
            out / "native-sqlite.json", safely_printable(sqlite_runs(args.sqlite))
        )
    if args.legacy:
        report["version_comparison"] = compare(cohorts["legacy"], cohorts["quality"])
    atomic_json(out / "report.json", safely_printable(report))
    atomic_json(out / "ripgrep.json", safely_printable(ripgrep))
    (out / "quality-tables.md").write_text(
        quality_tables(published_quality), encoding="utf-8"
    )
    with (out / "summary.csv").open("w", encoding="utf-8", newline="") as stream:
        write_csv(rows, stream)
    archive_runs(out / "observations.jsonl.gz", cohorts, paths)
    draw_charts(
        out,
        {**cohorts, "quality": published_quality},
        published_build,
        published_quality["environment"],
    )


if __name__ == "__main__":
    main()
