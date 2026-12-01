"""Exercise frame scoring with overt evidence recovered from local morphology."""

import csv
import json
import re
import sys
from collections import Counter
from pathlib import Path

from compare import choose, lookup
from nikl_frames import load_frames


TOKEN = re.compile(r"\w+")
BREAK = re.compile(r"[^\t ]")
MARKERS = re.compile(r"(에게서|한테서|으로부터|부터|에게|한테|에서|으로|로|에|보다|께|을|를|이|가)$")
QUOTES = ("는다고", "ㄴ다고", "다고", "라고", "냐고", "자고")


def read(path):
    with path.open(encoding="utf-8", newline="") as source:
        return list(csv.DictReader(source, delimiter="\t"))


def get_roles(observation):
    roles = {}
    for entry in observation["roles"].split(","):
        if entry:
            ordinal, role = entry.split(":")
            roles.setdefault(int(ordinal), set()).add(role)
    return roles


def attach_core(observation, target, tokens):
    marks = []
    for edge in observation["edges"].split(","):
        if not edge.startswith(("NominativePredicate:", "AccusativePredicate:")):
            continue
        kind, rest = edge.split(":")
        source, destination = map(int, rest.split(">"))
        if destination != target:
            continue
        acceptable = {"이", "가"} if kind == "NominativePredicate" else {"을", "를"}
        token = tokens[source - 1].group()
        if token[-1] in acceptable:
            marks.append((source, ("subject" if kind == "NominativePredicate" else "object", token[-1])))
    return marks


def first_adjacent_connector(observation, target, text, tokens):
    if target < 2:
        return None
    left, right = tokens[target - 2:target]
    if BREAK.search(text[left.end():right.start()]):
        return None
    bare = left.group()
    needle = (str(target - 1) + ":Connective=")
    records = [r.removeprefix(needle) for r in observation["records"].split(",") if r.startswith(needle)]
    encoded = bare.encode()
    for role, suffixes in (("quote", QUOTES), ("clause", ("기로",))):
        found = exact_ending(role, suffixes, bare, encoded, records)
        if found:
            return found
    return None


def exact_ending(role, suffixes, bare, encoded, records):
    for suffix in suffixes:
        if not bare.endswith(suffix):
            continue
        # Only use a final EC segment that overlaps the recognizable quotation suffix.
        offsets = (len(encoded) - len(suffix.encode()), len(encoded))
        for record in records:
            segment = record.split("+")[-1]
            match = re.fullmatch(r"(\d+)\.\.(\d+):EC", segment)
            if match and tuple(map(int, match.groups())) == offsets:
                return (role, "-" + suffix)
    return None


def obliques(observation, target, text, tokens):
    roles = get_roles(observation)
    observed = []
    for source in range(target - 1, 0, -1):
        left, right = tokens[source - 1:source + 1]
        if BREAK.search(text[left.end():right.start()]):
            break
        token_roles = roles.get(source, set())
        if token_roles & {"Adnominal", "Connective", "Final"} and not token_roles & {"Adverbial", "Nominal", "Subject", "Object"}:
            break
        suffix = MARKERS.search(left.group())
        if "Adverbial" in token_roles and suffix and suffix[0] not in {"이", "가", "을", "를"}:
            observed.append(("oblique", suffix[0]))
    return observed


def main():
    frames, fixture, ordinals, inventory = map(Path, sys.argv[1:])
    positions = dict(row.split("\t") for row in ordinals.read_text().splitlines())
    by_id = {row["id"]: row for row in read(inventory) if row["form"] == "NFC"}
    resource = load_frames(frames)
    metrics = Counter()
    all_kinds = Counter()
    for row in read(fixture):
        target, text = int(positions[row["id"]]), row["text"]
        tokens = list(TOKEN.finditer(text))
        observed = by_id[row["id"]]
        core = [slot for _, slot in attach_core(observed, target, tokens)]
        connector = first_adjacent_connector(observed, target, text, tokens)
        quote = connector if connector and connector[0] == "quote" else None
        structural = ([quote] if quote else core)
        scoped = ([connector] if connector else core)
        expanded = structural + obliques(observed, target, text, tokens)
        candidates = {key: lookup(resource, key) for key in (row["gold"], row["competitor"])}
        labels = {tuple(mark.split("=")) for mark in row["arguments"].split(",") if mark}
        for mark in set(expanded):
            all_kinds[row["split"], mark[0], "correct" if mark in labels else "additional"] += 1
        methods = {}
        for name, evidence in {"core": core, "structural": structural, "scoped": scoped,
                               "expanded": expanded}.items():
            picked = choose(evidence, candidates, "injective")
            outcome = "deferred" if picked is None else "correct" if picked == row["gold"] else "wrong"
            methods[name] = {"selected": picked, "outcome": outcome, "evidence": evidence}
            metrics[row["split"], name, outcome] += 1
        print(json.dumps({**row, "methods": methods}, ensure_ascii=False))
    print(dict(metrics), dict(all_kinds), file=sys.stderr)


if __name__ == "__main__":
    main()
