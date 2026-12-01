"""Measure the cost of optional frame evidence on already observed morphology."""

import argparse
import json
import resource
from pathlib import Path
from time import perf_counter_ns

from automatic import TOKEN, attach_core, first_adjacent_connector, obliques, read
from compare import choose, lookup
from nikl_frames import load_frames


def measure(mode, frames, fixture, ordinals, inventory):
    cases = read(fixture)
    positions = dict(line.split("\t") for line in ordinals.read_text().splitlines())
    by_id = {row["id"]: row for row in read(inventory) if row["form"] == "NFC"}
    start = perf_counter_ns()
    frame_index = load_frames(frames)
    initialization = perf_counter_ns() - start

    observations = []
    for _ in range(21):
        for row in cases:
            start = perf_counter_ns()
            target, text = int(positions[row["id"]]), row["text"]
            words = list(TOKEN.finditer(text))
            observed = by_id[row["id"]]
            context = [slot for _, slot in attach_core(observed, target, words)]
            if mode != "core":
                connector = first_adjacent_connector(observed, target, text, words)
                if connector and (mode == "scoped" or connector[0] == "quote"):
                    context = [connector]
                if mode == "expanded":
                    context += obliques(observed, target, text, words)
            evidence = perf_counter_ns()
            candidates = {key: lookup(frame_index, key) for key in (row["gold"], row["competitor"])}
            search = perf_counter_ns()
            choose(context, candidates, "injective")
            end = perf_counter_ns()
            observations.append((evidence - start, search - evidence, end - search, end - start))
    return {"initialization_ns": initialization,
            "peak_rss_native_units": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,
            "observations_ns": observations}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("core", "scoped", "expanded"))
    for name in ("frames", "fixture", "ordinals", "inventory"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    print(json.dumps(measure(args.mode, args.frames, args.fixture, args.ordinals, args.inventory)))
