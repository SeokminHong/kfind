"""Run the pinned analyzers on a source-reviewed fixture using existing adapters."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import platform
import resource
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "external"))
import refresh

from score import ratio


def capture_kiwi_variant(cases: list[dict], mode: str) -> dict:
    import kiwipiepy

    use_typo = mode in {"kiwi-typo", "kiwi-combined"}
    normalize_coda = mode in {"kiwi-coda", "kiwi-combined"}
    space_tolerance = 1 if mode in {"kiwi-spacing", "kiwi-combined"} else 0

    def initialize():
        tokenizer = kiwipiepy.Kiwi()
        tokenizer.global_config.space_tolerance = space_tolerance
        tokenizer.tokenize("")
        return tokenizer

    return refresh.capture_python_backend(
        cases,
        initialize,
        lambda tokenizer, text: refresh.kiwi_candidates(
            text, tokenizer.tokenize(
                text,
                normalize_coda=normalize_coda,
                typos="basic" if use_typo else None,
                typo_cost_threshold=2.5,
            )
        ),
        kiwipiepy.__version__,
        {
            "typos": "basic" if use_typo else None,
            "typo_cost_threshold": 2.5,
            "space_tolerance": space_tolerance,
            "normalize_coda": normalize_coda,
        },
    )


def exact_quality(cases: list[dict], results: list[dict]) -> dict:
    by_id = {result["id"]: result["matching_spans"] for result in results}
    tp = fp = tn = fn = overlaps = exact = 0
    for case in cases:
        spans = by_id[case["id"]]
        if case["expected"]:
            start, end = case["gold_byte_start"], case["gold_byte_end"]
            hit = any(span["byte_start"] == start and span["byte_end"] == end for span in spans)
            overlaps += any(span["byte_start"] < end and start < span["byte_end"] for span in spans)
            exact += int(hit)
            tp += int(hit)
            fn += int(not hit)
        else:
            fp += int(bool(spans))
            tn += int(not spans)
    quality = {
        "matrix": [tp, fp, tn, fn],
        "precision": ratio(tp, tp + fp),
        "recall": ratio(tp, tp + fn),
        "f1": 2 * tp / (2 * tp + fp + fn) if 2 * tp + fp + fn else None,
    }
    return {
        "raw": quality,
        "contract_adjusted": {"reviewed_cases": 0, **quality},
        "exact_raw_span": ratio(exact, overlaps),
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("backend", choices=(
        "kiwi", "kiwi-typo", "kiwi-spacing", "kiwi-coda", "kiwi-combined",
        "lindera", "mecab-ko", "komoran",
    ))
    parser.add_argument("fixture", type=Path)
    parser.add_argument("--lindera", type=Path)
    parser.add_argument("--komoran-classpath")
    args = parser.parse_args()
    cases = refresh.load_cases(args.fixture)
    if args.backend == "kiwi":
        result = refresh.capture_kiwi(cases)
    elif args.backend.startswith("kiwi-"):
        result = capture_kiwi_variant(cases, args.backend)
    elif args.backend == "lindera":
        if args.lindera is None:
            parser.error("--lindera must point to the pinned runner")
        result = refresh.capture_lindera(cases, args.fixture, args.lindera)
        if result["performance"]["peak_rss_kib"] is None:
            rss = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
            result["performance"]["peak_rss_kib"] = rss // 1024 if platform.system() == "Darwin" else rss
    elif args.backend == "mecab-ko":
        result = refresh.capture_mecab(cases)
    else:
        if args.komoran_classpath is None:
            parser.error("--komoran-classpath must contain KomoranRunner and the pinned jar")
        refresh.KOMORAN_CLASSPATH = args.komoran_classpath
        result = refresh.capture_komoran(cases)
    # getrusage reports bytes on Darwin and KiB on Linux. The Rust runner has its own probe.
    if platform.system() == "Darwin" and args.backend != "lindera":
        result["performance"]["peak_rss_kib"] //= 1024
    result["quality"] = exact_quality(cases, result["results"])
    print(json.dumps(result, ensure_ascii=False))


if __name__ == "__main__":
    main()
