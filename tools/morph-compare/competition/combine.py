"""Compare conflict abstention and corroboration over frame and lexical evidence."""

import json
import sys
from collections import Counter
from pathlib import Path


def read(path):
    return [json.loads(row) for row in path.read_text().splitlines()]


frame, lexical, auto = map(Path, sys.argv[1:4])
lexical_method = sys.argv[4] if len(sys.argv) > 4 else "lemmas"
metrics = Counter()
anchors = {row["id"]: row["choices"][lexical_method] for row in read(lexical)}
recovered = {row["id"]: row["methods"]["scoped"]["selected"] for row in read(auto)}
for row in read(frame):
    mark = row["methods"]["structural"]["selected"]
    word = anchors[row["id"]]
    surface = recovered[row["id"]]
    # An unrelated signal that chooses the other candidate must lead to abstention.
    methods = {
        "lexical": word,
        "manual_frame": mark,
        "automatic_frame": surface,
        "joint_agreement": word if word == surface else None,
        "joint_abstain": (word or surface) if not word or not surface or word == surface else None,
        "manual_joint_abstain": (word or mark) if not word or not mark or word == mark else None,
    }
    observations = {}
    for method, choice in methods.items():
        result = "deferred" if choice is None else "correct" if choice == row["gold"] else "wrong"
        observations[method] = {"selected": choice, "outcome": result}
        metrics[row["split"], method, result] += 1
    print(json.dumps({**row, "methods": observations}, ensure_ascii=False))
print(sorted(metrics.items()), file=sys.stderr)
