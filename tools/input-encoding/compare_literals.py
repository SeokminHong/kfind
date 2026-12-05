"""ASCII Literal과 LF 복합 질의의 동일 출력·실행 비용을 비교한다."""

import argparse
import hashlib
import json
import platform
import statistics
import tempfile
from pathlib import Path

from benchmark import measure


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--baseline-revision", required=True)
    parser.add_argument("--candidate-revision", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    binaries = {
        "baseline": args.baseline.resolve(),
        "candidate": args.candidate.resolve(),
    }
    report = {
        "revisions": {
            "baseline": args.baseline_revision,
            "candidate": args.candidate_revision,
        },
        "platform": platform.platform(),
        "python": platform.python_version(),
        "binary_sha256": {
            name: hashlib.sha256(path.read_bytes()).hexdigest()
            for name, path in binaries.items()
        },
        "warmups": 1,
        "runs": 5,
        "rows": [],
    }
    with tempfile.TemporaryDirectory(prefix="kfind-literal-bench-") as directory:
        root = Path(directory)
        ascii_path = root / "ascii256.txt"
        chunk = b"alpha\nbeta\n" + b"x" * (1024 * 1024 - 12) + b"\n"
        with ascii_path.open("wb") as file:
            for _ in range(256):
                file.write(chunk)
        compound = root / "compound.txt"
        compound.write_text(
            "앞\n권한\n검증 완료\n권한\n검증 완료\n뒤\n\n" * 10_000,
            encoding="utf-8",
            newline="\n",
        )
        workloads = [(ascii_path, ["--literal", "--count"], "alpha\nbeta")]
        for mode in ["--count", "--json"]:
            for query in ['"권한\n검증" lit:완료', '("권한\n검증"|lit:승인) lit:완료']:
                workloads.append((compound, [mode], query))
        for path, flags, query in workloads:
            commands = {
                name: [
                    str(binary),
                    "--embedded",
                    "--no-pager",
                    "--raw",
                    *flags,
                    query,
                    str(path),
                ]
                for name, binary in binaries.items()
            }
            values = {name: [] for name in binaries}
            for iteration in range(-1, 5):
                order = (
                    list(binaries) if iteration % 2 == 0 else list(reversed(binaries))
                )
                for name in order:
                    value = measure(
                        commands[name], normalize_native_json="--json" in flags
                    )
                    assert value["exit"] == 0 and not value["stderr"], value
                    if iteration >= 0:
                        values[name].append(value)
            comparison = (
                "normalized_stdout_sha256" if "--json" in flags else "stdout_sha256"
            )
            assert (
                len({value[comparison] for group in values.values() for value in group})
                == 1
            ), values
            report["rows"].append(
                {
                    "input_bytes": path.stat().st_size,
                    "input_sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
                    "commands": commands,
                    "query": query,
                    "flags": flags,
                    "observations": values,
                    "comparison": comparison,
                    "normalization": ["input_encoding"] if "--json" in flags else [],
                }
            )
            print(
                flags,
                {
                    name: round(
                        statistics.median(value["wall_ms"] for value in group), 2
                    )
                    for name, group in values.items()
                },
                flush=True,
            )
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
