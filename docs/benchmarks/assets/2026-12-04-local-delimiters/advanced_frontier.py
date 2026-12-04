import argparse
import hashlib
import json
import tempfile
from pathlib import Path

from dense_quiet import measure


CASES = [
    (4, "x사용자문서 ", "n:사용자", 0),
    (16, "x사용자문서 ", "n:사용자", 0),
    (4, "답이 아니라면 고친다. ", "adj:아니다", 1),
]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("resources", type=Path)
    args = parser.parse_args()
    builds = [("baseline", args.baseline.resolve()), ("candidate", args.candidate.resolve())]
    observations = []
    with tempfile.TemporaryDirectory(prefix="kfind-advanced-frontier-") as directory:
        path = Path(directory) / "input.txt"
        for size, unit, query, expected in CASES:
            unit = unit.encode()
            repetitions = size * 1024**2 // len(unit)
            length = repetitions * len(unit)
            digest = hashlib.sha256()
            with path.open("wb") as source:
                for start in range(0, repetitions, 4096):
                    block = unit * min(repetitions - start, 4096)
                    source.write(block)
                    digest.update(block)
            results = {"baseline": [], "candidate": []}
            for round_index in range(6):
                order = builds if round_index % 2 == 0 else reversed(builds)
                for label, binary in order:
                    outcome = measure(binary, args.resources.resolve(), path, "raw", "count",
                                      query, expected, ("--fuzzy", "--precise"))
                    assert outcome["input_bytes_read"] == length
                    if round_index:
                        results[label].append(outcome)
            observations.append({
                "bytes": length,
                "sha256": digest.hexdigest(),
                "query": query,
                "matching_lines": expected,
                "observations": results,
            })
    print(json.dumps(observations, indent=2))


if __name__ == "__main__":
    main()
