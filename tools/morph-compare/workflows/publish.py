from __future__ import annotations

import argparse
import csv
import gzip
import io
import json
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt

from compare import frontiers, index_pairs, write_csv
from run import ROOT, atomic_json


def load(path):
    return json.loads(path.read_bytes())


def median(row, field):
    return row.get(field, {}).get("median")


def chart(out, name, title, env, draw):
    plt.rcParams["svg.hashsalt"] = "kfind-benchmarks"
    fig, ax = plt.subplots(figsize=(11, 5.8), layout="constrained")
    ax.set_title(title, loc="left", size=14)
    fig.text(
        0.985,
        0.005,
        f"{env['cpu']} · {env['revision'][:12]} · report.json",
        ha="right",
        size=8,
    )
    draw(ax)
    ax.grid(axis="y", alpha=0.2)
    fig.savefig(out / f"{name}.svg", metadata={"Date": None})
    plt.close(fig)


def draw_charts(out, cohorts, build, env):
    rows = cohorts["quality"]["rows"]
    canonical = [
        row
        for row in rows
        if row["dataset"]["name"] == "canonical" and row.get("quality")
    ]
    noisy = [
        row for row in rows if row["dataset"]["name"] == "robust" and row.get("quality")
    ]
    corpus = [row for row in cohorts["corpus"]["rows"] if row.get("version")]
    repeat = [row for row in cohorts["repeat"]["rows"] if row.get("version")]

    def quality_latency(ax):
        series = [
            row
            for row in noisy
            if row["adapter"]
            in {
                "native-inflection-smart",
                "native-inflection-any",
                "native-exploratory",
                "kiwi-scan",
                "garu-scan",
                "mecab-ko-scan",
                "lindera-scan",
                "komoran-scan",
                "nori-lucene",
            }
        ]
        for row in series:
            x = median(row, "query_median_ns") / 1e3
            raw = 100 * row["quality"]["raw"]["recall"]
            adjusted = 100 * row["quality"]["contract_adjusted"]["recall"]
            point = ax.scatter(x, raw, s=37, label=row["adapter"])
            ax.scatter(x, adjusted, marker="+", color=point.get_facecolors()[0])
        ax.set(
            xscale="log",
            xlabel="Process median query time (µs; includes first compile on each case)",
            ylabel="Anchored recall (%)",
        )
        ax.legend(fontsize=8, ncol=2, title="Raw ● · contract-adjusted +")

    def precision_recall(ax):
        for row in canonical:
            if row["adapter"] not in {
                "native-inflection-smart",
                "native-inflection-any",
                "kiwi-scan",
                "mecab-ko-scan",
                "garu-scan",
                "nori-lucene",
                "lindera-scan",
                "komoran-scan",
            }:
                continue
            raw, adj = (row["quality"][panel] for panel in ("raw", "contract_adjusted"))
            point = ax.scatter(raw["recall"], raw["precision"], label=row["adapter"])
            ax.scatter(
                adj["recall"],
                adj["precision"],
                marker="+",
                color=point.get_facecolors()[0],
            )
        ax.set(xlabel="Recall", ylabel="Precision")
        ax.legend(fontsize=8, ncol=2, title="Raw ● · contract-adjusted +")

    def cumulative(ax):
        for row in repeat:
            if (
                row["dataset"]["layout"] != "split"
                or row["dataset"]["pattern"] != "mixed"
            ):
                continue
            if row["adapter"] not in {
                "literal-scan",
                "literal-trigram",
                "kiwi-scan",
                "kiwi-postings",
                "kiwi-sqlite",
                "native-inflection-any",
            }:
                continue
            points = [
                (int(count), value["median"] / 1e6)
                for count, value in row["prefix_ns"].items()
            ]
            ax.plot(*zip(*points), marker="o", label=row["adapter"])
        ax.set(
            xscale="log",
            yscale="log",
            xlabel="Number of queries",
            ylabel="Setup + measured query prefix (ms)",
        )
        ax.legend(fontsize=8)

    def stages(ax):
        series = [
            row
            for row in corpus
            if row["dataset"]["pattern"] == "mixed"
            and row["dataset"]["layout"] == "split"
            and row["dataset"]["byte_budget"] == 102400
        ]
        keys = sorted(
            {stage for row in series for stage in row["stages_ns"] if stage != "input"}
        )
        left = [0] * len(series)
        names = [row["adapter"] for row in series]
        for stage in keys:
            values = [
                row["stages_ns"].get(stage, {}).get("median", 0) / 1e6 for row in series
            ]
            ax.barh(names, values, left=left, label=stage)
            left = [value + offset for value, offset in zip(values, left, strict=True)]
        ax.set(xlabel="Directly observed setup stages (ms)")
        ax.legend(fontsize=7, ncol=2)

    def scaling(ax):
        for name in (
            "literal-scan",
            "kiwi-scan",
            "kiwi-sqlite",
            "native-inflection-any",
            "wasm-core",
            "nori-lucene",
        ):
            series = sorted(
                (
                    row
                    for row in corpus
                    if row["adapter"] == name
                    and row["dataset"]["layout"] == "split"
                    and row["dataset"]["pattern"] == "mixed"
                ),
                key=lambda row: row["dataset"]["bytes"],
            )
            if series:
                ax.plot(
                    [row["dataset"]["bytes"] for row in series],
                    [median(row, "prepared_median_ns") / 1e3 for row in series],
                    marker="o",
                    label=name,
                )
        ax.set(
            xscale="log",
            yscale="log",
            xlabel="Source UTF-8 bytes",
            ylabel="Prepared query median (µs)",
        )
        ax.legend(fontsize=8)

    def sizes(ax):
        series = [
            row
            for row in build["rows"]
            if row["target"] == "wasm" and row.get("artifacts")
        ]
        labels = [row["profile"] for row in series]
        for index, (label, field) in enumerate(
            [("raw", "bytes"), ("gzip 9", "gzip_bytes"), ("Brotli 5", "brotli_bytes")]
        ):
            ax.bar(
                [n + (index - 1) * 0.24 for n in range(len(series))],
                [row["artifacts"][0][field] / 1024**2 for row in series],
                0.24,
                label=label,
            )
        ax.set(xticks=range(len(labels)), xticklabels=labels, ylabel="WASM binary MiB")
        ax.legend()

    chart(
        out,
        "robust-latency-recall",
        "Robust fixture · 500 labelled searches",
        env,
        quality_latency,
    )
    chart(
        out,
        "canonical-precision-recall",
        "Canonical fixture · 1,000 labelled searches",
        env,
        precision_recall,
    )
    chart(
        out,
        "repeated-query-cost",
        "UD Korean-Kaist · split documents · mixed queries",
        env,
        cumulative,
    )
    chart(
        out,
        "setup-stages",
        "UD Korean-Kaist · 100 KiB budget · split documents",
        env,
        stages,
    )
    chart(
        out,
        "document-size",
        "UD Korean-Kaist · split documents · mixed queries",
        env,
        scaling,
    )
    chart(out, "wasm-build-size", "Node.js WASM release profiles", env, sizes)


def safely_printable(value):
    if isinstance(value, str):
        return value.replace(str(ROOT), "${REPO}")
    if isinstance(value, dict):
        return {key: safely_printable(item) for key, item in value.items()}
    if isinstance(value, list):
        return [safely_printable(item) for item in value]
    return value


def archive_runs(output, cohorts, paths):
    with output.open("wb") as destination, gzip.GzipFile(
        fileobj=destination, mtime=0, filename=""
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


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    for name in ("quality", "corpus", "repeat", "build", "browser", "ripgrep"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--legacy", type=Path)
    args = parser.parse_args()
    out = args.output
    out.mkdir(parents=True, exist_ok=True)
    labels = ["quality", "corpus", "repeat"] + (["legacy"] if args.legacy else [])
    paths = {name: getattr(args, name) for name in labels}
    cohorts = {name: load(path) for name, path in paths.items()}
    build, browser, ripgrep = (
        load(getattr(args, name)) for name in ("build", "browser", "ripgrep")
    )
    rows = [row for cohort in cohorts.values() for row in cohort["rows"]]
    parity = list(index_pairs(rows))
    if any(not row["same_hits"] for row in parity):
        parser.error("index and scan results differ")
    report = {
        "schema_version": 1,
        "cohorts": cohorts,
        "build": build,
        "browser": browser,
        "ripgrep": ripgrep,
        "index_parity": parity,
        "frontiers": list(frontiers(rows)),
    }
    if args.legacy:
        from compare import compare

        report["version_comparison"] = compare(cohorts["legacy"], cohorts["quality"])
    atomic_json(out / "report.json", safely_printable(report))
    with (out / "summary.csv").open("w", encoding="utf-8", newline="") as stream:
        write_csv(rows, stream)
    archive_runs(out / "observations.jsonl.gz", cohorts, paths)
    draw_charts(out, cohorts, build, cohorts["quality"]["environment"])


if __name__ == "__main__":
    main()
