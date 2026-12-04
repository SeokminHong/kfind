import argparse
import hashlib
import json
import re
import subprocess
import tempfile
import time
from pathlib import Path


def measure(binary, resources, path, scope, operation, query="n:사용자 v:검증하다", count=1, options=()):
    args = ["/usr/bin/time", "-l", binary, "--data-dir", resources, f"--{operation}"]
    if scope != "auto":
        args.append(f"--{scope}")
    args += [*options, "--", query, "-"]
    with path.open("rb", buffering=0) as source:
        start = time.monotonic_ns()
        run = subprocess.run(args, stdin=source, capture_output=True)
        elapsed_ms = (time.monotonic_ns() - start) / 1_000_000
        consumed = source.tell()
    assert run.stdout.strip() == (str(count).encode() if operation == "count" else b"")
    assert run.returncode == (0 if count else 1) or (
        scope == "text" and run.returncode == 2 and b": presentation-limit" in run.stderr
    ), run.stderr.decode()
    peak = re.search(rb"(\d+)\s+maximum resident set size", run.stderr)
    return {
        "ms": elapsed_ms,
        "rss": int(peak[1]),
        "input_bytes_read": consumed,
        "status": run.returncode,
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("resources", type=Path)
    args = parser.parse_args()
    builds = [
        ("baseline", args.baseline.resolve()),
        ("candidate", args.candidate.resolve()),
    ]
    unit = "사용자가 입력을 검증했다. ".encode()
    remaining = (32 * 1024**2) // len(unit)
    size = remaining * len(unit)
    digest = hashlib.sha256()
    observations = {}
    with tempfile.TemporaryDirectory(prefix="kfind-dense-first-") as directory:
        path = Path(directory) / "dense.txt"
        with path.open("wb") as source:
            while remaining:
                copies = min(remaining, 4_096)
                block = unit * copies
                source.write(block)
                digest.update(block)
                remaining -= copies
        for scope, operation in [("raw", "quiet"), ("auto", "quiet"), ("text", "quiet"), ("raw", "count")]:
            outcomes = {"baseline": [], "candidate": []}
            for round_index in range(6):
                for label, binary in builds if round_index % 2 == 0 else reversed(builds):
                    result = measure(binary, args.resources.resolve(), path, scope, operation)
                    if label == "candidate":
                        assert result["status"] == 0
                    if round_index:
                        outcomes[label].append(result)
            observations[f"{scope}_{operation}"] = outcomes
    print(json.dumps({"bytes": size, "sha256": digest.hexdigest(), "observations": observations}, indent=2))


if __name__ == "__main__":
    main()
