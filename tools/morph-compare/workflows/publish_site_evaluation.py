"""Publish Native measurements and score archived external spans with approved reviews."""

import argparse
from pathlib import Path

from run import atomic_json, dataset_record, named_path
from analysis import score
from datasets import fixture
from publish import archive_runs, load, quality_tables, safely_printable


def cases_without_reviews(documents, queries):
    return documents, [
        {
            key: value
            for key, value in query.items()
            if key not in ("contract_expected", "contract_reason")
        }
        for query in queries
    ]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--cohort", action="append", type=named_path, required=True)
    parser.add_argument("--fixture", action="append", type=named_path, required=True)
    parser.add_argument("--strict-fixtures", type=Path, required=True)
    parser.add_argument("--product-revision", required=True)
    args = parser.parse_args()
    paths = dict(args.cohort)
    cohorts = {name: load(path) for name, path in paths.items()}
    inputs = {}
    for name, path in args.fixture:
        documents, queries = fixture(path)
        strict_path = args.strict_fixtures / path.name
        strict_documents, strict_queries = fixture(strict_path)
        if cases_without_reviews(documents, queries) != cases_without_reviews(
            strict_documents, strict_queries
        ):
            raise ValueError(f"review changes strict inputs: {name}")
        inputs[name] = (
            documents,
            queries,
            dataset_record(name, strict_documents, strict_queries, [strict_path]),
            dataset_record(name, documents, queries, [path]),
        )

    rows = []
    for name, cohort in cohorts.items():
        for row in cohort["rows"]:
            dataset = row["dataset"]
            if dataset["name"] in inputs:
                documents, queries, before, after = inputs[dataset["name"]]
                key = dataset["input_sha256"]
                if key != after["input_sha256"]:
                    if (
                        key != before["input_sha256"]
                        or dataset["sources"][0]["sha256"] != before["sources"][0]["sha256"]
                    ):
                        raise ValueError(f"unexpected fixture: {name}/{dataset['name']}")
                    observations = (
                        load(paths[name].parent / "raw" / file)
                        for file in row["observations"][1:]
                    )
                    observation = next(run for run in observations if run["status"] == "ok")
                    quality = score(documents, queries, observation["samples"])
                    if quality["raw"] != row["quality"]["raw"]:
                        raise ValueError(f"rescoring changes strict quality: {name}/{dataset['name']}")
                    row = {
                        **row,
                        "measurement_dataset": dataset,
                        "dataset": {**dataset, **after},
                        "quality": quality,
                    }
            rows.append(row)

    report = safely_printable({
        "product_revision": args.product_revision,
        "environment": {name: cohort["environment"] for name, cohort in cohorts.items()},
        "rows": rows,
    })
    atomic_json(args.output / "report.json", report)
    (args.output / "quality-tables.md").write_text(quality_tables(report), encoding="utf8")
    archive_runs(args.output / "observations.jsonl.gz", cohorts, paths)


if __name__ == "__main__":
    main()
