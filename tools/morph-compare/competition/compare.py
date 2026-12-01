import csv
import json
import sys
from collections import Counter
from pathlib import Path

from nikl_frames import load_frames


ALLOMORPHS = {
    "가": "이", "를": "을", "와": "과", "로": "으로", "는": "은",
    "나": "이나", "라도": "이라도", "랑": "이랑",
}


def compatible_slot(role, mark, slot):
    forms = {ALLOMORPHS.get(form, form) for form in slot.markers}
    if role == "quote":
        return bool(forms & {"-고", mark})
    if ALLOMORPHS.get(mark, mark) not in forms:
        return False
    if role == "subject":
        return slot.number == 1
    if role == "complement":
        return slot.number != 1
    return True


def pattern_supports(pattern, observed, method):
    choices = [
        {slot.number for slot in pattern.slots if compatible_slot(role, mark, slot)}
        for role, mark in observed
    ]
    if not all(choices):
        return False
    if method not in {"injective", "structural"}:
        return True
    possible = [set()]
    for compatible in sorted(choices, key=len):
        possible = [used | {slot} for used in possible for slot in compatible - used]
        if not possible:
            return False
    return True


def lookup(index, key):
    pos, lemma = key.split(":")
    all_patterns = [p for s in index.get((lemma, pos), ()) for p in s.patterns]
    return [p for p in all_patterns if not p.unresolved]


def choose(observed, candidates, method):
    if method == "core":
        observed = [(r, m) for r, m in observed if r in {"subject", "object"}]
    if method == "structural":
        core = choose(observed, candidates, "core")
        if core is not None:
            return core
        observed = [(r, m) for r, m in observed if r != "oblique"]
    if not observed or any(not patterns for patterns in candidates.values()):
        return None
    supported = [
        key for key, patterns in candidates.items()
        if any(pattern_supports(pattern, observed, method) for pattern in patterns)
    ]
    return supported[0] if len(supported) == 1 else None


def main():
    resource, fixture = map(Path, sys.argv[1:])
    index = load_frames(resource)
    totals = Counter()
    with fixture.open(encoding="utf-8") as source:
        for row in csv.DictReader(source, delimiter="\t"):
            observed = [tuple(a.split("=")) for a in row["arguments"].split(",") if a]
            gold, competitor = row["gold"], row["competitor"]
            candidates = {key: lookup(index, key) for key in (gold, competitor)}
            result = {}
            for method in ("core", "inventory", "injective", "structural"):
                found = choose(observed, candidates, method)
                outcome = "deferred" if found is None else "correct" if found == gold else "wrong"
                totals[row["split"], method, outcome] += 1
                result[method] = {"outcome": outcome, "selected": found}
            print(json.dumps({**row, "patterns": {k: len(p) for k, p in candidates.items()},
                              "methods": result}, ensure_ascii=False))
    print(json.dumps({" ".join(key): value for key, value in sorted(totals.items())}), file=sys.stderr)


if __name__ == "__main__":
    main()
