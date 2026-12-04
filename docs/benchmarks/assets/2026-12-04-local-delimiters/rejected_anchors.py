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
    args = parser.parse_args()
    builds = [
        ("baseline", args.baseline.resolve()),
        ("candidate", args.candidate.resolve()),
    ]
    observations = []
    unit = "x사용자문서 ".encode()
    with tempfile.TemporaryDirectory(prefix="kfind-rejected-anchors-") as directory:
        path = Path(directory) / "rejected.txt"
        for size in [16, 32]:
            repetitions = size * 1024**2 // len(unit)
            digest = hashlib.sha256()
            with path.open("wb") as source:
                for start in range(0, repetitions, 4096):
                    block = unit * min(4096, repetitions - start)
                    source.write(block)
                    digest.update(block)
            results = {"baseline": [], "candidate": []}
            for round_index in range(6):
                for label, binary in builds if round_index % 2 == 0 else reversed(builds):
                    observation = measure(
                        binary, args.resources.resolve(), path, "raw", "count", "n:사용자", 0,
                    )
                    if round_index:
                        results[label].append(observation)
            observations.append({
                "bytes": repetitions * len(unit),
                "sha256": digest.hexdigest(),
                "observations": results,
            })
    print(json.dumps(observations, indent=2))


if __name__ == "__main__":
    main()
