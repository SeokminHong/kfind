from __future__ import annotations

import argparse
import json
import os
import platform
import subprocess
from pathlib import Path
from time import perf_counter_ns

from datasets import CORPUS_QUERIES, corpus, digest
from run import atomic_json, environment


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("runner", type=lambda value: Path(value).resolve())
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument(
        "--mode", choices=["off", "conservative", "exploratory"], default="exploratory"
    )
    parser.add_argument("--bytes", type=int, default=100 * 1024)
    parser.add_argument("--repeat", type=int, default=500)
    parser.add_argument(
        "--duration", type=int, default=3, help="Stack sampling seconds"
    )
    args = parser.parse_args()
    if platform.system() != "Darwin":
        parser.error("this stack collection entry point uses macOS sample")
    out = args.output
    out.mkdir(parents=True, exist_ok=True)
    documents, _ = corpus([args.source], args.bytes, "joined", "raw")
    query = next(query for query in CORPUS_QUERIES if query["id"] == "dense-predicate")
    request = {
        "documents": documents,
        "queries": [query],
        "schedule": [0] * args.repeat,
    }
    input_path = out / "workload.json"
    atomic_json(input_path, request)
    command = [str(args.runner), "inflection", "smart", "explicit", args.mode, "off"]
    runs = []
    for profiled in [False, True]:
        label = "profiled" if profiled else "reference"
        with input_path.open("rb") as source, (out / f"{label}.json").open(
            "wb"
        ) as output:
            started = perf_counter_ns()
            with subprocess.Popen(command, stdin=source, stdout=output) as process:
                if profiled:
                    subprocess.run(
                        [
                            "/usr/bin/sample",
                            str(process.pid),
                            str(args.duration),
                            "1",
                            "-file",
                            str(out / "stacks.txt"),
                        ],
                        check=True,
                        capture_output=True,
                    )
                status = process.wait()
            elapsed = perf_counter_ns() - started
            if status != 0:
                raise subprocess.CalledProcessError(status, command)
        runs.append({"profiled": profiled, "wall_ns": elapsed})
    reference = json.loads((out / "reference.json").read_bytes())
    profiled = json.loads((out / "profiled.json").read_bytes())
    if reference["samples"][0]["hits"] != profiled["samples"][0]["hits"]:
        raise ValueError("sampling changed returned spans")
    atomic_json(
        out / "report.json",
        {
            "environment": environment("python3"),
            "command": command,
            "executable_sha256": digest(args.runner),
            "source_sha256": digest(args.source),
            "input_sha256": digest(input_path),
            "resources": {
                key: digest(Path(os.environ[key]))
                for key in ("KFIND_COMPONENT_RESOURCE", "KFIND_FULL_POS_LEXICON")
                if key in os.environ
            },
            "duration_seconds": args.duration,
            "interval_ms": 1,
            "runs": runs,
        },
    )


if __name__ == "__main__":
    main()
