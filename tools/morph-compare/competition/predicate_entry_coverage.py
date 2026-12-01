"""Measure predicate identity evidence before consulting dictionary frames."""

import csv
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path


def rows(path):
    with path.open(encoding="utf-8", newline="") as source:
        return list(csv.DictReader(source, delimiter="\t"))


def source_stems(path, targets):
    recovered = defaultdict(set)
    with path.open(encoding="utf-8", newline="") as source:
        for surface, _, _, _, _, _, _, _, kind, initial, end, expression in csv.reader(source):
            key = surface, initial, end
            if kind != "Inflect" or key not in targets:
                continue
            head, _, _ = expression.partition("+")
            if head == "*":
                continue
            stem, pos, _ = head.split("/")
            if pos == initial:
                recovered[key].add(stem)
    return recovered


ENDINGS = {"Adnominal": "ETM", "Connective": "EC", "Final": "EF"}
KINDS = {"Verb": "VV", "Adjective": "VA"}
ALIGNED = re.compile(r"^0\.\.(\d+):(VV|VA)\+\1\.\.\d+:")
DERIVED = re.compile(r"^0\.\.(\d+):(NNG|XR)\+\1\.\.(\d+):XS([AV])\+\3\.\.\d+:")
AFFIX = re.compile(r"^0\.\.(\d+):(?:NNG|XR)\+\1\.\.(\d+):(XS[AV])((?:\+(?:E[PCF]|ETM|ETN))+)")


def path_candidates(records, ordinal, surface, role):
    terminal = ENDINGS[role]
    prefix = f"{ordinal}:{role}="
    cases = {"current": set(), "separated": set()}
    affix_segments = set()
    token = surface.encode("utf-8")
    for path in records.split(","):
        if not path.startswith(prefix):
            continue
        payload, _, lexical = path.removeprefix(prefix).partition("+aligned:")
        if payload.startswith("generated:"):
            _, lemma, pos, _ = payload.split(":")
            if pos in KINDS:
                cases["current"].add(f"{KINDS[pos]}:{lemma}")
        if lexical:
            lemma, pos = lexical.split(":")
            cases["current"].add(f"{KINDS[pos]}:{lemma}")
        if payload.rsplit("+", 1)[-1].rsplit(":", 1)[-1] != terminal:
            continue
        if fused := AFFIX.match(payload):
            root_end, segment_end, derivation, endings = fused.groups()
            root, suffix = token[:int(root_end)], token[int(root_end):int(segment_end)]
            affix_segments.add((root.decode("utf-8"), (
                suffix.decode("utf-8"), derivation, endings.rsplit("+", 1)[1],
            )))
        stem = ALIGNED.match(payload)
        derived = DERIVED.match(payload)
        if stem:
            end, pos = stem.groups()
        elif derived:
            _, _, end, suffix_pos = derived.groups()
            pos = f"V{suffix_pos}"
        else:
            continue
        cases["separated"].add(f'{pos}:{token[:int(end)].decode("utf-8")}다')
    return cases, affix_segments


def evaluate(gold_path, corpus_path, observation_path, inflect_path, frames_path):
    corpus = {row["id"]: row["text"] for row in rows(corpus_path)}
    observations = {row["id"]: row["records"] for row in rows(observation_path)
                    if row["form"] == "NFC"}
    gold = rows(gold_path)
    targets = []
    for row in gold:
        words = list(re.finditer(r"\w+", corpus[row["id"]]))
        start, end = words[int(row["ordinal"]) - 1].span()
        surface = corpus[row["id"]][start:end]
        path = path_candidates(observations[row["id"]], row["ordinal"], surface, row["role"])
        targets.append((row, start, end, surface, path))
    lookups = set()
    for row, _, _, surface, (_, affixes) in targets:
        lookups.update((surface, pos, ENDINGS[row["role"]]) for pos in KINDS.values())
        lookups.update(key for _, key in affixes)
    source = source_stems(inflect_path, lookups)
    frames = {f'{row["pos"]}:{row["lemma"]}' for row in rows(frames_path) if row["patterns"] != "[]"}
    totals = defaultdict(Counter)
    for row, start, end, surface, (methods, affixes) in targets:
        identity = row["gold"]
        methods["source"] = {f"{pos}:{stem}다" for pos in KINDS.values()
                             for stem in source[surface, pos, ENDINGS[row["role"]]]}
        methods["path-affix"] = {f"V{key[1][-1]}:{root}{stem}다"
                                 for root, key in affixes for stem in source[key]}
        methods["embedded-paths"] = methods["current"] | methods["separated"]
        methods["all"] = methods["embedded-paths"] | methods["source"] | methods["path-affix"]
        for method, values in methods.items():
            for scope in (row["role"], "all"):
                hits = totals[f"{scope}/{method}"]
                hits["cases"] += 1
                hits["correct"] += identity in values
                hits["additional"] += len(values - {identity})
                hits["true_frame"] += identity in values and identity in frames
                hits["any_frame"] += bool(values & frames)
                hits["frame_available"] += identity in frames
        text = corpus[row["id"]]
        # Testkit uses UTF-8 while the WASM API reports UTF-16 code units.
        utf16 = lambda offset: len(text[:offset].encode("utf-16-le")) // 2
        print(json.dumps({**row, "text": text, "start": utf16(start), "end": utf16(end),
                          "candidates": {key: sorted(values) for key, values in methods.items()}},
                         ensure_ascii=False))
    print(json.dumps(totals, sort_keys=True), file=sys.stderr)


if __name__ == "__main__":
    evaluate(*map(Path, sys.argv[1:]))
