#!/usr/bin/env python3
from __future__ import annotations

import argparse
import base64
import fnmatch
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import sys
from dataclasses import asdict, dataclass
from functools import cache
from pathlib import Path
from time import perf_counter_ns

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE.parent))
from python.adapters import PREDICATE_TAGS, coarse_pos
from analysis import process_summary, run_metrics, score
from datasets import CORPUS_QUERIES, corpus, digest, fixture, intent

SCHEMA_VERSION = 1
RESOURCES = {
    "KFIND_FULL_POS_LEXICON": "full-pos.sha256",
    "KFIND_COMPONENT_RESOURCE": "morphology-component-compact.sha256",
    "KFIND_PREDICATE_FRAMES": "predicate-frames.sha256",
}
SIZES = {
    "quick": [1024],
    "standard": [1024, 10 * 1024, 100 * 1024],
    "full": [
        1024,
        10 * 1024,
        100 * 1024,
        1024**2,
        10 * 1024**2,
        100 * 1024**2,
        1024**3,
    ],
    "stress": [1024**2, 10 * 1024**2],
}
SEJONG_TAGS = """NNG NNP NNB NNBC NP NR SN VV VX VA VCP VCN MM MAG MAJ
                 JKS JKC JKG JKO JKB JKV JKQ JX JC IC""".split()


@dataclass(frozen=True)
class Adapter:
    name: str
    semantics: str
    command: tuple[str, ...]
    language: str
    artifacts: tuple[str, ...] = ()
    resources: tuple[tuple[str, str], ...] = ()
    compound: bool = False

    def supports(self, query):
        if query.get("kind") == "compound":
            return self.compound
        if self.semantics == "analyzed-lemma-pos":
            return any(coarse_pos(tag) == query.get("pos") for tag in SEJONG_TAGS)
        return True


def adapters(args, resources):
    for mode in ("scan", "regex", "trigram"):
        yield Adapter(
            f"literal-{mode}",
            "raw-literal",
            (args.python, str(HERE / "python_worker.py"), "literal", mode),
            "python",
        )
    for backend, modes in [
        ("kiwi", ("scan", "postings", "sqlite")),
        ("mecab-ko", ("scan",)),
    ]:
        for mode in modes:
            yield Adapter(
                f"{backend}-{mode}",
                "analyzed-lemma-pos",
                (args.python, str(HERE / "python_worker.py"), backend, mode),
                "python",
            )
    for backend, external in (("lindera", args.lindera), ("komoran", args.komoran)):
        if external:
            artifacts = (
                (str(external),)
                if backend == "lindera"
                else tuple(
                    str(external / name)
                    for name in ("KomoranRunner.class", "komoran.jar")
                )
            )
            yield Adapter(
                f"{backend}-scan",
                "analyzed-lemma-pos",
                (
                    args.python,
                    str(HERE / "python_worker.py"),
                    backend,
                    "scan",
                    "--external",
                    str(external),
                ),
                "python",
                artifacts,
            )
    if args.garu:
        package = args.garu.parent.parent
        yield Adapter(
            "garu-scan",
            "analyzed-lemma-pos",
            ("node", str(HERE / "node_worker.mjs"), "garu", str(args.garu)),
            "node",
            tuple(
                str(package / item)
                for item in (
                    "package.json",
                    "pkg/garu_wasm_bg.wasm",
                    "models/base.gmdl",
                )
            ),
        )
    common = {
        key: value
        for key, value in resources.items()
        if key != "KFIND_PREDICATE_FRAMES"
    }
    if args.native and "KFIND_FULL_POS_LEXICON" in common:
        yield Adapter(
            "native-embedded-any",
            "kfind-morphology",
            (
                str(args.native),
                "inflection",
                "any",
                "explicit",
                "off",
                "off",
            ),
            "rust",
            compound=True,
        )
    for label, expand, boundary, tagging, robust, precision in [
        ("literal", "literal", "any", "untagged", "off", "off"),
        ("inflection-any", "inflection", "any", "explicit", "off", "off"),
        ("inflection-token", "inflection", "token", "explicit", "off", "off"),
        ("inflection-smart", "inflection", "smart", "explicit", "off", "off"),
        ("smart-untagged", "inflection", "smart", "untagged", "off", "off"),
        ("derivation", "derivation", "smart", "explicit", "off", "off"),
        ("robust-off", "inflection", "smart", "explicit", "compiled-off", "off"),
        ("conservative", "inflection", "smart", "explicit", "conservative", "off"),
        ("exploratory", "inflection", "smart", "explicit", "exploratory", "off"),
        ("syntax", "inflection", "smart", "explicit", "off", "syntax"),
        ("frame", "inflection", "smart", "explicit", "off", "frame"),
        (
            "conservative-syntax",
            "inflection",
            "smart",
            "explicit",
            "conservative",
            "syntax",
        ),
        (
            "conservative-frame",
            "inflection",
            "smart",
            "explicit",
            "conservative",
            "frame",
        ),
    ]:
        required = "KFIND_COMPONENT_RESOURCE" in resources or boundary != "smart"
        if (
            args.native
            and required
            and (precision != "frame" or "KFIND_PREDICATE_FRAMES" in resources)
        ):
            profile = resources if precision == "frame" else common
            semantics = (
                "canonical-literal" if expand == "literal" else "kfind-morphology"
            )
            yield Adapter(
                f"native-{label}",
                semantics,
                (str(args.native), expand, boundary, tagging, robust, precision),
                "rust",
                resources=tuple(sorted(profile.items())),
                compound=precision == "off" and expand != "literal",
            )
    for label, binding in args.wasm:
        yield Adapter(
            f"wasm-{label}",
            "kfind-morphology",
            (
                "node",
                str(HERE / "node_worker.mjs"),
                "kfind",
                str(binding),
            ),
            "node",
            (
                str(binding.with_name("kfind_bg.wasm")),
                str(binding.parent / "package.json"),
            ),
            tuple(sorted(common.items())),
            compound=True,
        )
    if args.nori:
        jars = tuple(str(path) for path in sorted(args.nori.glob("*.jar")))
        binary = str(args.nori / "NoriSearch.class")
        yield Adapter(
            "nori-lucene",
            "nori-term-union",
            (
                "java",
                "-XX:ActiveProcessorCount=1",
                "-cp",
                os.pathsep.join((str(args.nori), *jars)),
                "NoriSearch",
            ),
            "jvm",
            (binary, str(HERE / "NoriSearch.java"), *jars),
        )


def command_output(command):
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    return result.stdout.strip() if result.returncode == 0 else None


@cache
def file_identity(name):
    path = Path(name)
    if path.is_file():
        return {"path": str(path), "sha256": digest(path), "bytes": path.stat().st_size}
    return {"path": str(path), "missing": True}


def environment(python):
    os_name = platform.system()
    return {
        "revision": command_output(["git", "rev-parse", "HEAD"]),
        "platform": platform.platform(),
        "machine": platform.machine(),
        "logical_cpu_count": os.cpu_count(),
        "filesystem_block_bytes": os.statvfs(ROOT).f_frsize,
        "cpu": (
            command_output(["sysctl", "-n", "machdep.cpu.brand_string"])
            if os_name == "Darwin"
            else command_output(["lscpu", "-J"])
        ),
        "memory": (
            command_output(["sysctl", "-n", "hw.memsize"])
            if os_name == "Darwin"
            else (
                Path("/proc/meminfo").read_text().splitlines()[0]
                if Path("/proc/meminfo").exists()
                else None
            )
        ),
        "rustc": command_output(["rustc", "-Vv"]) if shutil.which("rustc") else None,
        "node": command_output(["node", "--version"]) if shutil.which("node") else None,
        "java": command_output(["java", "--version"]) if shutil.which("java") else None,
        "python": command_output([python, "--version"]),
        "python_packages": command_output([python, "-m", "pip", "freeze"]),
        "clock": "monotonic",
        "os_file_cache": "uncontrolled",
        "threads": {"kiwi": 1},
    }


def atomic_json(path, value):
    pending = path.with_suffix(".tmp")
    with pending.open("w", encoding="utf-8") as out:
        json.dump(value, out, ensure_ascii=False, separators=(",", ":"))
        out.write("\n")
    pending.replace(path)


def identity(value):
    return hashlib.sha256(
        json.dumps(value, ensure_ascii=False, sort_keys=True).encode()
    ).hexdigest()


def capture(adapter, payload):
    timing = ("-l",) if platform.system() == "Darwin" else ("-v",)
    command = adapter.command
    if platform.system() in ("Darwin", "Linux"):
        command = ("/usr/bin/time", *timing, *command)
    child_env = {
        key: value for key, value in os.environ.items() if key not in RESOURCES
    }
    child_env.update(adapter.resources)
    child_env.update({"PYTHONHASHSEED": "0", "LC_ALL": "C.UTF-8"})
    if adapter.name.startswith("wasm-") or adapter.name.startswith("garu-"):
        package = Path(
            adapter.artifacts[-1]
            if adapter.name.startswith("wasm-")
            else adapter.artifacts[0]
        )
        version = json.loads(package.read_text(encoding="utf-8"))["version"]
        child_env[
            (
                "KFIND_BENCH_WASM_VERSION"
                if adapter.name.startswith("wasm-")
                else "KFIND_BENCH_GARU_VERSION"
            )
        ] = version
    started = perf_counter_ns()
    result = subprocess.run(
        command, cwd=ROOT, env=child_env, input=payload, capture_output=True
    )
    total_ns = perf_counter_ns() - started
    stderr = result.stderr.decode(errors="replace")
    if result.returncode:
        return {
            "status": "failed",
            "exit_code": result.returncode,
            "stderr": stderr,
            "process_total_ns": total_ns,
        }
    run = json.loads(result.stdout)
    rss = re.search(r"(\d+)\s+maximum resident set size", stderr)
    if not rss:
        rss = re.search(r"Maximum resident set size \(kbytes\):\s*(\d+)", stderr)
    run["peak_rss_bytes"] = (
        int(rss[1]) * (1024 if platform.system() == "Linux" else 1) if rss else None
    )
    return {
        "status": "ok",
        "process_total_ns": total_ns,
        "process_stats": stderr,
        **run,
    }


def verify_run(run, documents, queries, schedule):
    if [sample["query"] for sample in run["samples"]] != schedule:
        raise ValueError("worker returned a different schedule")
    boundaries = {}
    recorded = set()
    for sample in run["samples"]:
        index = sample["query"]
        hits = sample["hits"]
        if (hits is None) != (index in recorded):
            raise ValueError(f"missing or repeated spans for query {index}")
        recorded.add(index)
        for doc, start, end in hits or ():
            if (
                not 0 <= doc < len(documents)
                or queries[index].get("document", doc) != doc
            ):
                raise ValueError("hit refers to an unexpected document")
            if doc not in boundaries:
                boundaries[doc] = documents[doc]["text"].encode()
            body = boundaries[doc]
            if not 0 <= start < end <= len(body):
                raise ValueError(f"bad byte span {doc}/{start}/{end}")
            body[start:end].decode()


def prepare_workload(adapter, documents, queries, repeat, pattern):
    supported = [i for i, query in enumerate(queries) if adapter.supports(query)]
    if not supported:
        return None, []
    if any("expected" in query for query in queries):
        schedule = supported
    elif pattern == "same":
        schedule = [supported[0]] * repeat
    else:
        schedule = [supported[i % len(supported)] for i in range(repeat)]
    configured_queries = [
        {
            **query,
            "pos_tags": [
                tag for tag in SEJONG_TAGS if coarse_pos(tag) == query.get("pos")
            ],
            "predicate": any(
                coarse_pos(tag) == query.get("pos") for tag in PREDICATE_TAGS
            ),
        }
        for query in queries
    ]
    return {
        "documents": documents,
        "queries": configured_queries,
        "schedule": schedule,
    }, supported


def observation(adapter, env, workload, data_id, directory, iteration):
    artifact_names = [
        shutil.which(adapter.command[0]) or adapter.command[0],
        *adapter.artifacts,
    ]
    artifact_names.extend(item for item in adapter.command[1:] if Path(item).is_file())
    artifacts = [file_identity(name) for name in artifact_names]
    resources = [file_identity(path) for _, path in adapter.resources]
    key = {
        "adapter": asdict(adapter),
        "artifacts": artifacts,
        "resources": resources,
        "dataset": data_id,
        "schedule": workload["schedule"],
        "iteration": iteration,
        "environment": env,
        "schema_version": SCHEMA_VERSION,
    }
    path = directory / f"{identity(key)}.json"
    if path.exists():
        result = json.loads(path.read_text(encoding="utf-8"))
        if result["status"] == "ok":
            return result, path.name
    try:
        if adapter.language == "jvm":
            documents, queries = workload["documents"], workload["queries"]
            encode = lambda text: base64.b64encode(text.encode()).decode()
            lines = [
                str(len(documents)),
                *(encode(doc["text"]) for doc in documents),
                str(len(queries)),
            ]
            lines.extend(
                f"{query.get('document', -1)}\t{encode(query['query'])}"
                for query in queries
            )
            lines.append(",".join(map(str, workload["schedule"])))
            payload = ("\n".join(lines) + "\n").encode()
        else:
            payload = json.dumps(
                workload, ensure_ascii=False, separators=(",", ":")
            ).encode()
        result = capture(adapter, payload)
        if result["status"] == "ok":
            verify_run(
                result, workload["documents"], workload["queries"], workload["schedule"]
            )
    except (ValueError, OSError, KeyError, TypeError, IndexError) as error:
        result = {"status": "failed", "error": f"{type(error).__name__}: {error}"}
    atomic_json(path, {**key, **result})
    return result, path.name


def dataset_record(name, documents, queries, sources, **details):
    return {
        "name": name,
        "sources": [file_identity(str(path)) for path in sources],
        "input_sha256": identity({"documents": documents, "queries": queries}),
        "documents": len(documents),
        "queries": len(queries),
        "bytes": sum(len(doc["text"].encode()) for doc in documents),
        "characters": sum(len(doc["text"]) for doc in documents),
        **details,
    }


def summarize(adapter, dataset, documents, queries, supported, runs):
    successful = [run for run, _ in runs[1:] if run["status"] == "ok"]
    record = {
        "adapter": adapter.name,
        "semantics": adapter.semantics,
        "language": adapter.language,
        "dataset": dataset,
        "observations": [name for _, name in runs],
        "observations_failed": sum(run["status"] != "ok" for run, _ in runs),
        "unsupported_query_ids": [
            q["id"] for i, q in enumerate(queries) if i not in supported
        ],
    }
    if not successful:
        return record
    first = successful[0]
    outcomes = [
        {
            row["query"]: sorted(row["hits"])
            for row in run["samples"]
            if row["hits"] is not None
        }
        for run in successful
    ]
    if any(outcome != outcomes[0] for outcome in outcomes[1:]):
        record["inconsistent_results"] = True
    metrics = [run_metrics(run) for run in successful]
    median = lambda values: process_summary(list(values))
    record.update(
        {
            "version": first["version"],
            "quality": score(documents, queries, first["samples"]),
            "hit_digest": identity(outcomes[0]),
            "process_total_ns": median(run["process_total_ns"] for run in successful),
            "peak_rss_bytes": median(
                run["peak_rss_bytes"]
                for run in successful
                if run["peak_rss_bytes"] is not None
            ),
            "stages_ns": {
                stage: median(run["stages_ns"][stage] for run in successful)
                for stage in first["stages_ns"]
            },
            "first_query_ns": median(item["first_query_ns"] for item in metrics),
            "query_median_ns": median(item["query_ns"]["median"] for item in metrics),
            "query_p95_ns": median(
                item["query_ns"]["p95"] for item in metrics if "p95" in item["query_ns"]
            ),
            "prepared_median_ns": median(
                item["prepared_query_ns"]["median"]
                for item in metrics
                if item["prepared_query_ns"]
            ),
            "queries_per_second": median(
                item["queries_per_second"] for item in metrics
            ),
            "prefix_ns": {
                count: median(item["prefix_ns"][count] for item in metrics)
                for count in metrics[0]["prefix_ns"]
            },
            "index_with_source_bytes": first.get("index_with_source_bytes"),
            "index_bytes": first.get("index_bytes"),
            "updates_ns": {
                kind: median(run["updates_ns"][kind] for run in successful)
                for kind in first.get("updates_ns", {})
            },
            "candidate_documents": first["samples"]
            and metrics[0]["candidate_documents"],
            "tokens": first.get("tokens"),
            "zero_width_tokens": first.get("zero_width_tokens"),
            "schedule_sha256": identity(
                [sample["query"] for sample in first["samples"]]
            ),
            "structural_verification_incomplete_queries": sum(
                bool(sample.get("structural_verification_incomplete"))
                for sample in first["samples"]
            ),
            "analyzer_stages_ns": {
                stage: median(run["analyzer_stages_ns"][stage] for run in successful)
                for stage in first.get("analyzer_stages_ns", {})
            },
            "analyzer_peak_rss_bytes": median(
                run["analyzer_peak_rss_bytes"]
                for run in successful
                if "analyzer_peak_rss_bytes" in run
            ),
        }
    )
    return record


def run_dataset(selected, env, dataset, documents, queries, args, raw_dir, patterns):
    rows = []
    for pattern in patterns:
        plans = [
            (
                adapter,
                *prepare_workload(adapter, documents, queries, args.repeat, pattern),
            )
            for adapter in selected
        ]
        runs = {adapter.name: [] for adapter in selected}
        outcome_dataset = {**dataset, "pattern": pattern}
        for iteration in range(args.runs + 1):
            rotated = iteration % len(plans)
            for adapter, workload, _ in plans[rotated:] + plans[:rotated]:
                if workload is not None:
                    observed = observation(
                        adapter, env, workload, outcome_dataset, raw_dir, iteration
                    )
                    runs[adapter.name].append(observed)
        for adapter, _, supported in plans:
            rows.append(
                summarize(
                    adapter,
                    outcome_dataset,
                    documents,
                    queries,
                    supported,
                    runs[adapter.name],
                )
            )
        print(
            f"{dataset['name']} {pattern}: {len(plans)} configurations",
            file=sys.stderr,
            flush=True,
        )
    return rows


def named_path(raw):
    name, separator, path = raw.partition("=")
    if not name or not separator or not path:
        raise argparse.ArgumentTypeError("expected NAME=PATH")
    return name, Path(path).resolve()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--level", choices=SIZES, default="quick")
    parser.add_argument(
        "--backend", action="append", help="Adapter glob. May be repeated."
    )
    parser.add_argument("--fixture", action="append", default=[], type=named_path)
    parser.add_argument("--intent", type=Path)
    parser.add_argument("--corpus-source", action="append", default=[], type=Path)
    parser.add_argument(
        "--corpus-normalization", choices=["raw", "nfc", "nfd", "mixed"], default="raw"
    )
    parser.add_argument(
        "--size", action="append", type=int, help="Byte budget. May be repeated."
    )
    parser.add_argument("--runs", default=5, type=int)
    parser.add_argument("--repeat", type=int)
    parser.add_argument(
        "--query", action="append", help="Corpus query ID glob. May be repeated."
    )
    parser.add_argument("--python", default=sys.executable)
    parser.add_argument("--native", type=lambda path: Path(path).resolve())
    parser.add_argument("--wasm", action="append", default=[], type=named_path)
    parser.add_argument("--garu", type=lambda path: Path(path).resolve())
    parser.add_argument("--nori", type=lambda path: Path(path).resolve())
    parser.add_argument("--lindera", type=lambda path: Path(path).resolve())
    parser.add_argument("--komoran", type=lambda path: Path(path).resolve())
    args = parser.parse_args()
    args.repeat = (
        args.repeat
        or {"quick": 12, "standard": 100, "full": 1000, "stress": 100}[args.level]
    )
    if args.runs < 1 or args.repeat < 1 or any(size < 1 for size in args.size or []):
        parser.error("runs, repeat and size must be positive")
    resources = {}
    for key, checksum in RESOURCES.items():
        if raw := os.environ.get(key):
            path = Path(raw).resolve()
            if digest(path) != (ROOT / "data/generated" / checksum).read_text().strip():
                parser.error(f"{key} does not match {checksum}")
            resources[key] = str(path)
    patterns = args.backend or ["literal-*", "native-*", "wasm-*"]
    selected = [
        adapter
        for adapter in adapters(args, resources)
        if any(fnmatch.fnmatchcase(adapter.name, pattern) for pattern in patterns)
    ]
    missing = [
        pattern
        for pattern in (args.backend or [])
        if not any(fnmatch.fnmatchcase(adapter.name, pattern) for adapter in selected)
    ]
    if missing or not selected:
        parser.error(f"no configured adapter for {missing or patterns}")
    env = environment(args.python)
    harness = [
        Path(__file__),
        HERE / "datasets.py",
        HERE / "analysis.py",
        HERE / "external_workers.py",
        HERE.parent / "python/adapters.py",
        HERE.parent / "python/quality.py",
    ]
    env["harness_sha256"] = {path.name: digest(path) for path in harness}
    raw_dir = args.output / "raw"
    raw_dir.mkdir(parents=True, exist_ok=True)
    rows = []
    fixture_paths = [(name, path, fixture) for name, path in args.fixture]
    if args.intent:
        fixture_paths.append(("intent", args.intent, intent))
    if not (fixture_paths or args.corpus_source):
        source = ROOT / "tools/morph-compare/real_corpus/intent-tasks.tsv"
        fixture_paths.append(("intent", source, intent))
    for name, path, load in fixture_paths:
        documents, queries = load(path)
        record = dataset_record(name, documents, queries, [path], layout="fixture")
        rows.extend(
            run_dataset(
                selected, env, record, documents, queries, args, raw_dir, ["fixture"]
            )
        )
    skipped = []
    sizes = (args.size or SIZES[args.level]) if args.corpus_source else ()
    corpus_queries = [
        query
        for query in CORPUS_QUERIES
        if any(
            fnmatch.fnmatchcase(query["id"], pattern) for pattern in args.query or ["*"]
        )
    ]
    if sizes and not corpus_queries:
        parser.error("no matching corpus queries")
    for size in sizes:
        for layout in ("split", "joined") if args.level != "quick" else ("split",):
            documents, reached_budget = corpus(
                args.corpus_source, size, layout, args.corpus_normalization
            )
            if not documents or not documents[0]["text"]:
                parser.error(f"no documents fit within {size} bytes")
            record = dataset_record(
                f"corpus-{size}-{layout}",
                documents,
                corpus_queries,
                args.corpus_source,
                layout=layout,
                byte_budget=size,
                normalization=args.corpus_normalization,
            )
            if not reached_budget and record["bytes"] < 0.95 * size:
                skipped.append({**record, "reason": "insufficient source bytes"})
                continue
            patterns = ["same", "mixed"] if args.level != "quick" else ["mixed"]
            rows.extend(
                run_dataset(
                    selected,
                    env,
                    record,
                    documents,
                    corpus_queries,
                    args,
                    raw_dir,
                    patterns,
                )
            )
    atomic_json(
        args.output / "report.json",
        {
            "schema_version": SCHEMA_VERSION,
            "environment": env,
            "level": args.level,
            "rows": rows,
            "skipped_datasets": skipped,
        },
    )
    print(args.output / "report.json")
    return int(
        not rows
        or any(
            row["observations_failed"] or row.get("inconsistent_results")
            for row in rows
        )
    )


if __name__ == "__main__":
    sys.exit(main())
