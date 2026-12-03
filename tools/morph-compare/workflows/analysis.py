from __future__ import annotations

import math
import random
import statistics
from collections import Counter, defaultdict

from python.quality import (
    contract_quality_metrics,
    contract_span_predictions,
    quality_metrics,
)


def describe(values: list[int | float]) -> dict:
    ordered = sorted(values)
    count = len(ordered)
    if not count:
        return {}
    result = {
        "n": count,
        "mean": statistics.mean(ordered),
        "median": statistics.median(ordered),
        "min": ordered[0],
        "max": ordered[-1],
        "stdev": statistics.stdev(ordered) if count > 1 else None,
    }
    for percentile, minimum in [(90, 100), (95, 100), (99, 1000)]:
        if count >= minimum:
            result[f"p{percentile}"] = ordered[math.ceil(count * percentile / 100) - 1]
    return result


def process_summary(values: list[int | float]) -> dict:
    result = describe(values)
    if len(values) >= 5:
        rng = random.Random(0)
        medians = sorted(
            statistics.median(rng.choices(values, k=len(values))) for _ in range(2000)
        )
        result["median_bootstrap_95"] = [medians[49], medians[1949]]
    return result


def span_counts(expected, found, overlaps):
    matched = {}

    def assign(gold, seen):
        for hit in found:
            intersects = gold[0] < hit[1] and hit[0] < gold[1]
            if hit in seen or not (intersects if overlaps else gold == hit):
                continue
            seen.add(hit)
            if hit not in matched or assign(matched[hit], seen):
                matched[hit] = gold
                return True
        return False

    tp = sum(assign(gold, set()) for gold in expected)
    return Counter(tp=tp, fp=len(found) - tp, fn=len(expected) - tp)


def detection_metrics(values):
    tp, fp, fn, tn = (values[field] for field in ("tp", "fp", "fn", "tn"))
    ratio = lambda n, d: n / d if d else None
    return {
        **values,
        "precision": ratio(tp, tp + fp),
        "recall": ratio(tp, tp + fn),
        **{
            f"f{beta}": ratio(
                (1 + beta**2) * tp, (1 + beta**2) * tp + fp + beta**2 * fn
            )
            for beta in (1, 2, 3)
        },
        "fnr": ratio(fn, tp + fn),
        "fpr": ratio(fp, fp + tn) if "tn" in values else None,
    }


def score(documents, queries, samples):
    hits = {
        sample["query"]: sample["hits"]
        for sample in samples
        if sample["hits"] is not None
    }
    cases = [
        case
        for index, case in enumerate(queries)
        if "expected" in case and index in hits
    ]
    if not cases:
        return None
    predictions, matches, doc_predictions = {}, {}, {}
    exact, overlap = Counter(), Counter()
    duplicates = returned = anchored = annotated = exhaustive = 0
    for index, case in enumerate(queries):
        if "expected" not in case or index not in hits:
            continue
        case_id = case["id"]
        ranges = [(start, end) for _, start, end in hits[index]]
        unique = sorted(set(ranges))
        returned += len(ranges)
        duplicates += len(ranges) - len(unique)
        gold = case.get("gold_spans")
        if gold is None:
            start, end = case.get("gold_byte_start"), case.get("gold_byte_end")
            gold = [] if start is None or not case["expected"] else [[start, end]]
        gold = list(map(tuple, gold))
        overlap_counts = span_counts(gold, unique, True)
        doc_predictions[case_id] = bool(unique)
        predictions[case_id] = bool(overlap_counts["tp"]) if gold else bool(unique)
        matches[case_id] = [
            {"byte_start": start, "byte_end": end} for start, end in unique
        ]
        if gold:
            annotated += len(gold)
            anchored += span_counts(gold, unique, False)["tp"]
        if case.get("exhaustive"):
            exhaustive += 1
            exact.update(span_counts(gold, unique, False))
            overlap.update(overlap_counts)
    adjusted = contract_span_predictions(cases, predictions, matches)
    document_contract = contract_quality_metrics(cases, doc_predictions)

    def panel(rows):
        raw = quality_metrics(rows, predictions)
        contract = contract_quality_metrics(rows, adjusted)
        counts = {
            field: contract[f"contract_{field}"] for field in ("tp", "fp", "fn", "tn")
        }
        return {
            "raw": detection_metrics(raw),
            "contract_adjusted": detection_metrics(counts),
            "reviewed_cases": contract["reviewed_cases"],
        }

    groups = {}
    for field in ("pos", "genre", "source", "noise_class", "noise_scope"):
        grouped = defaultdict(list)
        for case in cases:
            if case.get(field):
                grouped[case[field]].append(case)
        if grouped:
            groups[field] = {label: panel(rows) for label, rows in grouped.items()}
    return {
        **panel(cases),
        "document_raw": detection_metrics(quality_metrics(cases, doc_predictions)),
        "document_contract_adjusted": detection_metrics(
            {
                field: document_contract[f"contract_{field}"]
                for field in ("tp", "fp", "fn", "tn")
            }
        ),
        "by": groups,
        "annotated_positive_occurrences": annotated,
        "exact_annotated_recall": anchored / annotated if annotated else None,
        "exhaustive_cases": exhaustive,
        "exact_occurrence": detection_metrics(exact) if exhaustive else None,
        "overlap_occurrence": detection_metrics(overlap) if exhaustive else None,
        "returned": returned,
        "duplicates": duplicates,
        "duplicate_rate": duplicates / returned if returned else 0,
        "target_bytes": sum(
            len(documents[case["document"]]["text"].encode()) for case in cases
        ),
    }


def run_metrics(run):
    samples = run["samples"]
    costs = [sample["total_ns"] for sample in samples]
    setup = sum(
        value
        for stage, value in run["stages_ns"].items()
        if stage not in ("input", "index_reopen_schema")
    )
    return {
        "setup_ns": setup,
        "first_query_ns": costs[0],
        "query_ns": describe(costs),
        "compile_ns": describe(
            [sample["compile_ns"] for sample in samples if sample["compile_ns"] is not None]
        ),
        "search_ns": describe([sample["search_ns"] for sample in samples if "search_ns" in sample]),
        "result_ns": describe([sample["result_ns"] for sample in samples if "result_ns" in sample]),
        "prepared_query_ns": describe(
            [sample["total_ns"] for sample in samples if sample["compile_ns"] is None]
        ),
        "prefix_ns": {
            str(count): setup + sum(costs[:count])
            for count in (1, 5, 10, 50, 100, 500, 1000)
            if count <= len(costs)
        },
        "candidate_documents": describe(
            [sample["candidate_documents"] for sample in samples]
        ),
        "queries_per_second": len(costs) * 1e9 / sum(costs),
    }
