import argparse
import hashlib
import json
import tempfile
from pathlib import Path

from dense_quiet import measure


CASES = [
    ("auto", "x사용자문서 ", "n:사용자", 0, (1, 1)),
    ("text", "사용자가 입력을 검증했다 ", "n:사용자 v:검증하다", 1, (2, 0)),
]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("resources", type=Path)
    args = parser.parse_args()
    observations = []
    with tempfile.TemporaryDirectory(prefix="kfind-plain-frontier-") as directory:
        path = Path(directory) / "input.md"
        for scope, unit, query, count, statuses in CASES:
            unit = unit.encode()
            for size in [16, 32]:
                repetitions = size * 1024**2 // len(unit)
                length = repetitions * len(unit)
                digest = hashlib.sha256()
                with path.open("wb") as source:
                    for start in range(0, repetitions, 4_096):
                        block = unit * min(repetitions - start, 4_096)
                        source.write(block)
                        digest.update(block)
                builds = [
                    ("baseline", args.baseline.resolve(), statuses[0]),
                    ("candidate", args.candidate.resolve(), statuses[1]),
                ]
                results = {"baseline": [], "candidate": []}
                for round_index in range(6):
                    order = builds if round_index % 2 == 0 else reversed(builds)
                    for label, binary, status in order:
                        outcome = measure(binary, args.resources.resolve(), path, scope, "count", query, count)
                        assert outcome["status"] == status
                        assert outcome["input_bytes_read"] == length
                        if round_index:
                            results[label].append(outcome)
                observations.append({
                    "bytes": length,
                    "sha256": digest.hexdigest(),
                    "scope": scope,
                    "matching_lines": count,
                    "observations": results,
                })
    print(json.dumps(observations, indent=2))


if __name__ == "__main__":
    main()
