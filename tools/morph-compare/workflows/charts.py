from __future__ import annotations

import io

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt


def median(row, field):
    return row.get(field, {}).get("median")


def chart(out, name, title, cpu, source, draw):
    plt.rcParams["svg.hashsalt"] = "kfind-benchmarks"
    fig, ax = plt.subplots(figsize=(11, 5.8), layout="constrained")
    ax.set_title(title, loc="left", size=14)
    fig.text(
        0.985,
        0.005,
        f"{cpu} · report.json · {source}",
        ha="right",
        size=8,
    )
    draw(ax)
    ax.grid(axis="y", alpha=0.2)
    svg = io.StringIO()
    fig.savefig(svg, format="svg", metadata={"Date": None})
    (out / f"{name}.svg").write_text(
        "\n".join(line.rstrip() for line in svg.getvalue().splitlines()) + "\n",
        encoding="utf-8",
    )
    plt.close(fig)


def draw_charts(out, cohorts, build):
    rows = cohorts["quality"]["rows"]
    quality_source = "quality"
    if "upstream_quality" in cohorts:
        quality_source = "quality + upstream_quality"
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

    def wiki_scale(ax):
        rows = [row for row in cohorts["scale"]["rows"] if row.get("version")]
        for adapter in sorted({row["adapter"] for row in rows}):
            series = sorted(
                (row for row in rows if row["adapter"] == adapter),
                key=lambda row: row["dataset"]["bytes"],
            )
            sizes = [row["dataset"]["bytes"] for row in series]
            (line,) = ax.plot(
                sizes,
                [median(row, "first_query_ns") / 1e6 for row in series],
                marker="o",
                label=f"{adapter} · query",
            )
            ax.plot(
                sizes,
                [median(row, "process_total_ns") / 1e6 for row in series],
                marker="s",
                linestyle="--",
                color=line.get_color(),
                label=f"{adapter} · full process",
            )
        ax.set(
            xscale="log",
            yscale="log",
            xlabel="Original UTF-8 bytes",
            ylabel="Time (ms)",
        )
        ax.legend(fontsize=8)

    def tradeoffs(ax):
        series = [
            row
            for row in noisy
            if row["adapter"].startswith("native-")
            and row["semantics"] == "kfind-morphology"
        ]
        series.sort(key=lambda row: median(row, "query_median_ns"))
        frontier = []
        best = 0
        for row in series:
            x = median(row, "query_median_ns") / 1e3
            raw = row["quality"]["raw"]["f2"]
            adj = row["quality"]["contract_adjusted"]["f2"]
            ax.scatter(x, raw, color="#245a99")
            ax.scatter(x, adj, color="#ab5c22", marker="+")
            if raw > best:
                best = raw
                frontier.append((x, raw))
                ax.annotate(
                    row["adapter"].removeprefix("native-"),
                    (x, raw),
                    xytext=(4, 4),
                    textcoords="offset points",
                    fontsize=8,
                )
        ax.step(*zip(*frontier), where="post", label="Raw F2 frontier")
        ax.set(
            xscale="log",
            xlabel="Process median query time (µs)",
            ylabel="F2 (raw ●, adjusted +)",
        )
        ax.legend()

    def memory(ax):
        series = [
            row
            for row in corpus
            if row["dataset"]["byte_budget"] == 102400
            and row["dataset"]["pattern"] == "mixed"
            and row["dataset"]["layout"] == "split"
        ]
        positions = range(len(series))
        ax.barh(
            positions,
            [median(row, "peak_rss_bytes") / 1024**2 for row in series],
            label="Process RSS",
            height=0.4,
        )
        indexed = [
            (pos, row.get("index_bytes") or row.get("index_with_source_bytes"))
            for pos, row in zip(positions, series, strict=True)
        ]
        ax.barh(
            [pos + 0.4 for pos, size in indexed if size],
            [size / 1024**2 for _, size in indexed if size],
            label="On-disk index",
            height=0.4,
        )
        ax.set(
            xscale="log",
            xlabel="MiB",
            yticks=positions,
            yticklabels=[row["adapter"] for row in series],
        )
        ax.legend()

    def ablation(ax):
        modes = [
            "native-inflection-smart",
            "native-robust-off",
            "native-conservative",
            "native-exploratory",
            "native-syntax",
            "native-frame",
            "native-conservative-syntax",
            "native-conservative-frame",
        ]
        group = {row["adapter"]: row for row in noisy}
        baseline = group[modes[0]]
        labels, data = [], []
        for name in modes:
            if name not in group:
                continue
            row = group[name]
            labels.append(name.removeprefix("native-"))
            data.append(
                [
                    100
                    * (
                        row["quality"]["raw"]["recall"]
                        - baseline["quality"]["raw"]["recall"]
                    ),
                    100
                    * (
                        row["quality"]["contract_adjusted"]["recall"]
                        - baseline["quality"]["contract_adjusted"]["recall"]
                    ),
                    100
                    * (
                        median(row, "query_median_ns")
                        / median(baseline, "query_median_ns")
                        - 1
                    ),
                    100
                    * (
                        median(row, "peak_rss_bytes")
                        / median(baseline, "peak_rss_bytes")
                        - 1
                    ),
                ]
            )
        import numpy as np

        array = np.array(data)
        scale = np.maximum(1, np.max(np.abs(array), axis=0))
        ax.imshow(array / scale, vmin=-1, vmax=1, cmap="coolwarm", aspect="auto")
        for row, values in enumerate(data):
            for col, value in enumerate(values):
                color = "white" if abs(value / scale[col]) > 0.75 else "black"
                ax.text(
                    col, row, f"{value:+.1f}", ha="center", va="center", color=color
                )
        ax.set(
            yticks=range(len(labels)),
            yticklabels=labels,
            xticks=range(4),
            xticklabels=["Raw recall pp", "Adjusted recall pp", "Latency %", "RSS %"],
        )

    chart(
        out,
        "robust-latency-recall",
        "Robust fixture · 500 labelled searches",
        cohorts["quality"]["environment"]["cpu"],
        quality_source,
        quality_latency,
    )
    chart(
        out,
        "canonical-precision-recall",
        "Canonical fixture · 1,000 labelled searches",
        cohorts["quality"]["environment"]["cpu"],
        "quality",
        precision_recall,
    )
    chart(
        out,
        "repeated-query-cost",
        "UD Korean-Kaist · split documents · mixed queries",
        cohorts["repeat"]["environment"]["cpu"],
        "repeat",
        cumulative,
    )
    chart(
        out,
        "setup-stages",
        "UD Korean-Kaist · 100 KiB budget · split documents",
        cohorts["corpus"]["environment"]["cpu"],
        "corpus",
        stages,
    )
    chart(
        out,
        "document-size",
        "UD Korean-Kaist · split documents · mixed queries",
        cohorts["corpus"]["environment"]["cpu"],
        "corpus",
        scaling,
    )
    chart(
        out,
        "wasm-build-size",
        "Node.js WASM release profiles",
        build["environment"]["cpu"],
        "build",
        sizes,
    )
    if "scale" in cohorts:
        chart(
            out,
            "wikipedia-scale",
            "Korean Wikipedia · first no-hit query",
            cohorts["scale"]["environment"]["cpu"],
            "scale",
            wiki_scale,
        )
    chart(
        out,
        "pareto-f2",
        "Native modes · Robust fixture",
        cohorts["quality"]["environment"]["cpu"],
        quality_source,
        tradeoffs,
    )
    chart(
        out,
        "memory-and-index-size",
        "UD Korean-Kaist · 100 KiB budget · split documents",
        cohorts["corpus"]["environment"]["cpu"],
        "corpus",
        memory,
    )
    chart(
        out,
        "feature-ablation",
        "Robust fixture · deltas against native Smart",
        cohorts["quality"]["environment"]["cpu"],
        quality_source,
        ablation,
    )
