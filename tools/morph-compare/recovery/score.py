"""Score raw-span recovery without changing the source annotations."""

from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import json
import math
from pathlib import Path
import random


def ratio(numerator: int, denominator: int) -> dict:
    if denominator == 0:
        return {"count": numerator, "total": denominator, "rate": None, "wilson95": None}
    z = 1.959963984540054
    rate = numerator / denominator
    scale = 1 + z * z / denominator
    center = (rate + z * z / (2 * denominator)) / scale
    half_width = z * math.sqrt((rate * (1 - rate) + z * z / (4 * denominator)) / denominator) / scale
    return {
        "count": numerator,
        "total": denominator,
        "rate": rate,
        "wilson95": [max(0, center - half_width), min(1, center + half_width)],
    }


def paired_interval(deltas: list[int]) -> list[float] | None:
    if not deltas:
        return None
    counts = Counter(deltas)
    rng = random.Random(73178)
    bootstrap = sorted(
        sum(rng.choices((-1, 0, 1), [counts[key] for key in (-1, 0, 1)], k=len(deltas))) / len(deltas)
        for _ in range(10_000)
    )
    return [bootstrap[249], bootstrap[9749]]


def indexed(rows: list[dict]) -> dict[str, dict]:
    values = {row["id"]: row for row in rows}
    if len(values) != len(rows):
        raise ValueError("duplicate case ID")
    return values


def ranges(case: dict, result: dict) -> set[tuple[int, int]]:
    raw = case["text"].encode()
    spans = set()
    for match in result["spans"]:
        start, end = match["byte_start"], match["byte_end"]
        if not 0 <= start < end <= len(raw):
            raise ValueError(f"{case['id']} has invalid offsets {start}..{end}")
        raw[start:end].decode()
        spans.add((start, end))
    return spans


def evaluate(cases: list[dict], off: dict[str, dict], on: dict[str, dict], overlap: bool) -> dict:
    decisions = {"off": Counter(), "candidate": Counter()}
    recoveries = Counter()
    by_rule: dict[str, Counter] = {}
    deltas = []
    losses = 0
    retained = 0
    exact = 0
    provenance = Counter()
    for case in cases:
        ident = case["id"]
        before, after = ranges(case, off[ident]), ranges(case, on[ident])
        reported = { (entry["span"]["byte_start"], entry["span"]["byte_end"]): entry
                     for entry in on[ident].get("recoveries", []) }
        if not after - before <= reported.keys():
            raise ValueError(f"{ident} added a span without recovery evidence")
        losses += len(before - after)
        expected = case["expected"]
        gold = (case["gold_byte_start"], case["gold_byte_end"])
        if expected:
            if overlap:
                accepts = lambda spans: any(left < gold[1] and gold[0] < right for left, right in spans)
            else:
                accepts = lambda spans: gold in spans
            old_hit, new_hit = accepts(before), accepts(after)
            deltas.append(int(new_hit) - int(old_hit))
            retained += int(old_hit and new_hit)
            exact += int(gold in after)
            decisions["off"]["tp" if old_hit else "fn"] += 1
            decisions["candidate"]["tp" if new_hit else "fn"] += 1
        else:
            decisions["off"]["fp" if before else "tn"] += 1
            decisions["candidate"]["fp" if after else "tn"] += 1
            recoveries["negative_cases"] += int(bool(after - before))
        for span in after - before:
            evidence = reported[span]
            rule = evidence["rule_id"]
            outcome = "exact" if expected and span == gold else "extra"
            recoveries[outcome] += 1
            by_rule.setdefault(rule, Counter())[outcome] += 1
            if "gold_rule_id" in case:
                provenance["reviewed"] += 1
                provenance["correct"] += int(
                    rule == case["gold_rule_id"] and evidence["edit_cost"] == case["gold_edit_cost"]
                )

    raw_quality = {}
    for mode, counts in decisions.items():
        tp, fp, tn, fn = (counts[key] for key in ("tp", "fp", "tn", "fn"))
        raw_quality[mode] = {
            "matrix": [tp, fp, tn, fn],
            "precision": ratio(tp, tp + fp),
            "recall": ratio(tp, tp + fn),
            "f1": 2 * tp / (2 * tp + fp + fn) if 2 * tp + fp + fn else None,
        }
    total_negative = decisions["candidate"]["fp"] + decisions["candidate"]["tn"]
    return {
        "raw": raw_quality,
        "contract_adjusted": {"reviewed_cases": 0, **raw_quality},
        "recall_delta": sum(deltas) / len(deltas) if deltas else None,
        "paired_bootstrap95": paired_interval(deltas),
        "baseline_ranges_lost": losses,
        "canonical_retention": ratio(retained, decisions["off"]["tp"]),
        "robust_only_exact_precision": ratio(recoveries["exact"], recoveries["exact"] + recoveries["extra"]),
        "over_acceptance": ratio(recoveries["negative_cases"], total_negative),
        "exact_raw_span": ratio(exact, decisions["candidate"]["tp"]),
        "provenance_accuracy": ratio(provenance["correct"], provenance["reviewed"]),
        "new_spans_by_rule": by_rule,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("fixture", type=Path)
    parser.add_argument("off", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--overlap", action="store_true")
    args = parser.parse_args()
    contents = args.fixture.read_bytes()
    cases = [json.loads(line) for line in contents.splitlines() if line.strip()]
    if any("contract_expected" in case for case in cases):
        raise ValueError("this scorer requires a fixture without contract adjustments")
    input_id = hashlib.sha256(contents).hexdigest()
    off, on = [json.loads(path.read_text()) for path in (args.off, args.candidate)]
    if off["fixture_sha256"] != input_id or on["fixture_sha256"] != input_id:
        raise ValueError("runner results must use the same fixture bytes")
    base, candidate = indexed(off["results"]), indexed(on["results"])
    if base.keys() != candidate.keys() or base.keys() != indexed(cases).keys():
        raise ValueError("fixture and execution IDs differ")
    groups = {}
    for key in ("noise_scope", "noise_class"):
        groups[key] = {
            label: evaluate([case for case in cases if case.get(key) == label], base, candidate, args.overlap)
            for label in sorted({case[key] for case in cases if key in case})
        }
    print(json.dumps({
        "overall": evaluate(cases, base, candidate, args.overlap),
        "by": groups,
    }, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
