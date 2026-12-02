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


def outcome(spans: set[tuple[int, int]], expected: bool, gold: tuple, overlap: bool) -> str:
    if not expected:
        return "fp" if spans else "tn"
    if gold in spans or (overlap and any(left < gold[1] and gold[0] < right for left, right in spans)):
        return "tp"
    return "fn"


def evaluate(cases: list[dict], off: dict[str, dict], on: dict[str, dict], overlap: bool) -> dict:
    decisions = {"off": Counter(), "candidate": Counter()}
    transitions = Counter()
    recoveries = Counter()
    by_rule: dict[str, Counter] = {}
    deltas = []
    losses = 0
    exact = Counter()
    returned_spans = Counter()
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
        previous, current = outcome(before, expected, gold, overlap), outcome(after, expected, gold, overlap)
        decisions["off"][previous] += 1
        decisions["candidate"][current] += 1
        transitions[f"{previous}_to_{current}"] += 1
        returned_spans["off"] += len(before)
        returned_spans["candidate"] += len(after)
        if expected:
            deltas.append(int(current == "tp") - int(previous == "tp"))
            exact["off"] += int(gold in before)
            exact["candidate"] += int(gold in after)
        else:
            recoveries["negative_cases"] += int(bool(after - before))
        for span in after - before:
            evidence = reported[span]
            rule = evidence["rule_id"]
            span_outcome = "exact" if expected and span == gold else "extra"
            recoveries[span_outcome] += 1
            by_rule.setdefault(rule, Counter())[span_outcome] += 1
            if "gold_rule_id" in case:
                provenance["reviewed"] += 1
                provenance["correct"] += int(
                    rule == case["gold_rule_id"] and evidence["edit_cost"] == case["gold_edit_cost"]
                )

    raw_quality = {}
    for mode, counts in decisions.items():
        tp, fp, tn, fn = (counts[key] for key in ("tp", "fp", "tn", "fn"))
        f_scores = {}
        for beta in (1, 2, 3):
            numerator = (1 + beta**2) * tp
            denominator = numerator + beta**2 * fn + fp
            f_scores[f"f{beta}"] = numerator / denominator if denominator else None
        raw_quality[mode] = {
            "matrix": [tp, fp, tn, fn],
            "precision": ratio(tp, tp + fp),
            "recall": ratio(tp, tp + fn),
            **f_scores,
            "fn_rate": ratio(fn, tp + fn),
            "exact_span_recall": ratio(exact[mode], tp + fn),
            "false_positive_density": ratio(fp, len(cases)),
            "extra_span_density": (returned_spans[mode] - exact[mode]) / len(cases) if cases else None,
        }
    total_negative = decisions["candidate"]["fp"] + decisions["candidate"]["tn"]
    return {
        "raw": raw_quality,
        "contract_adjusted": {"reviewed_cases": 0, **raw_quality},
        "recall_delta": sum(deltas) / len(deltas) if deltas else None,
        "paired_bootstrap95": paired_interval(deltas),
        "baseline_ranges_lost": losses,
        "transitions": dict(sorted(transitions.items())),
        "cost_delta": {
            str(weight): weight * (decisions["candidate"]["fn"] - decisions["off"]["fn"])
            + decisions["candidate"]["fp"] - decisions["off"]["fp"]
            for weight in (1, 2, 5, 10)
        },
        "canonical_retention": ratio(transitions["tp_to_tp"], decisions["off"]["tp"]),
        "robust_only_exact_precision": ratio(recoveries["exact"], recoveries["exact"] + recoveries["extra"]),
        "over_acceptance": ratio(recoveries["negative_cases"], total_negative),
        "exact_raw_span": ratio(exact["candidate"], decisions["candidate"]["tp"]),
        "provenance_accuracy": ratio(provenance["correct"], provenance["reviewed"]),
        "new_spans_by_rule": by_rule,
    }


def case_details(cases: list[dict], base: dict, candidate: dict, overlap: bool) -> list[dict]:
    details = []
    for case in cases:
        ident = case["id"]
        before, after = ranges(case, base[ident]), ranges(case, candidate[ident])
        expected = case["expected"]
        gold = (case["gold_byte_start"], case["gold_byte_end"])
        previous, current = outcome(before, expected, gold, overlap), outcome(after, expected, gold, overlap)
        exact_span_missing = expected and gold not in after
        if before == after and not exact_span_missing:
            continue
        details.append({
            **case,
            "baseline_outcome": previous,
            "candidate_outcome": current,
            "baseline_spans": sorted(before),
            "candidate_spans": sorted(after),
            "exact_span_missing": exact_span_missing,
            "baseline_recovery_diagnostics": base[ident].get("recovery_diagnostics"),
            "candidate_recovery_diagnostics": candidate[ident].get("recovery_diagnostics"),
            "baseline_recoveries": base[ident].get("recoveries", []),
            "candidate_recoveries": candidate[ident].get("recoveries", []),
            "candidate_recovery_trace": candidate[ident].get("recovery_trace"),
        })
    return details


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("fixture", type=Path)
    parser.add_argument("off", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--overlap", action="store_true")
    parser.add_argument("--cases", action="store_true", help="include misses and changed ranges")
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
    for key in ("noise_scope", "noise_class", "pos"):
        groups[key] = {
            label: evaluate([case for case in cases if case.get(key) == label], base, candidate, args.overlap)
            for label in sorted({case[key] for case in cases if key in case})
        }
    print(json.dumps({
        "overall": evaluate(cases, base, candidate, args.overlap),
        "by": groups,
        **({"cases": case_details(cases, base, candidate, args.overlap)} if args.cases else {}),
    }, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
