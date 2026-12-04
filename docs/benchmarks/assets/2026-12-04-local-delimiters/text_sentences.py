import argparse
import hashlib
import json
import tempfile
from pathlib import Path

from dense_quiet import measure


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("resources", type=Path)
    parser.add_argument("--sizes", nargs="+", type=int, default=[16, 32])
    parser.add_argument("--scopes", nargs="+", choices=["auto", "text"], default=["auto", "text"])
    args = parser.parse_args()
    builds = [
        ("baseline", args.baseline.resolve()),
        ("candidate", args.candidate.resolve()),
    ]
    unit = "사용자가 입력을 검증했다. ".encode()
    observations = []
    with tempfile.TemporaryDirectory(prefix="kfind-text-sentences-") as directory:
        path = Path(directory) / "paragraph.md"
        for size in args.sizes:
            repetitions = size * 1024**2 // len(unit)
            length = repetitions * len(unit)
            digest = hashlib.sha256()
            with path.open("wb") as source:
                for start in range(0, repetitions, 4_096):
                    block = unit * min(repetitions - start, 4_096)
                    source.write(block)
                    digest.update(block)
            for scope in args.scopes:
                results = {"baseline": [], "candidate": []}
                for round_index in range(6):
                    order = builds if round_index % 2 == 0 else reversed(builds)
                    for label, binary in order:
                        outcome = measure(binary, args.resources.resolve(), path, scope, "count")
                        assert outcome["status"] == (2 if label == "baseline" and scope == "text" else 0)
                        assert outcome["input_bytes_read"] == length
                        if round_index:
                            results[label].append(outcome)
                observations.append({
                    "bytes": length,
                    "sha256": digest.hexdigest(),
                    "scope": scope,
                    "observations": results,
                })
    print(json.dumps(observations, indent=2))


if __name__ == "__main__":
    main()
