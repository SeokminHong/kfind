import bz2
import json
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from analysis import describe, span_counts
from datasets import corpus
from external_workers import hephaex_projection
from run import Adapter, prepare_workload, verify_run
from python_worker import index_delete, index_insert, sqlite_setup, trigram_ids


class WorkflowTests(unittest.TestCase):
    def test_hephaex_projects_compacted_offsets_to_source_bytes(self):
        tokens = [
            {"surface": "첫줄", "pos": "NNG", "start": 0, "end": 6},
            {"surface": "학교", "pos": "NNG", "start": 6, "end": 12},
        ]
        projected = hephaex_projection("첫\u2003줄 학교", tokens, 10)
        self.assertEqual(
            {(span.lemma, span.byte_start, span.byte_end) for span in projected},
            {("첫줄", 10, 19), ("학교", 20, 26)},
        )

    def test_wiki_local_archive_keeps_article_provenance(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)
            archive = path / "wiki.xml.bz2"
            output = path / "docs.jsonl"
            xml = """<mediawiki xmlns="http://www.mediawiki.org/xml/export-0.11/">
            <page><title>이름</title><ns>0</ns><redirect title="대상"/></page>
            <page><title>대상</title><ns>0</ns><revision><id>12</id><text>본문</text></revision></page>
            </mediawiki>"""
            archive.write_bytes(bz2.compress(xml.encode()))
            subprocess.run(
                [
                    sys.executable,
                    str(Path(__file__).with_name("prepare_wiki.py")),
                    str(archive),
                    str(output),
                    "--bytes",
                    "7",
                ],
                check=True,
            )
            self.assertEqual(
                json.loads(output.read_bytes()),
                {"title": "대상", "revision": "12", "text": "본문"},
            )

    def test_whole_document_boundary_is_distinct_from_source_exhaustion(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "input.jsonl"
            path.write_text('{"text":"한글"}\n{"text":"테스트"}\n', encoding="utf-8")
            docs, reached_budget = corpus([path], 10, "split", "raw")
            self.assertEqual(docs, [{"text": "한글\n"}])
            self.assertTrue(reached_budget)
            docs, reached_budget = corpus([path], 100, "joined", "raw")
            self.assertEqual(docs, [{"text": "한글\n테스트\n"}])
            self.assertFalse(reached_budget)

    def test_overlapping_predictions_are_matched_once_with_reassignment(self):
        expected = [(0, 8), (8, 12)]
        predictions = [(0, 3), (6, 10)]
        self.assertEqual(
            span_counts(expected, predictions, True), {"tp": 2, "fp": 0, "fn": 0}
        )
        self.assertEqual(
            span_counts(expected, [(0, 12)], True), {"tp": 1, "fp": 0, "fn": 1}
        )
        self.assertEqual(
            span_counts(expected, predictions, False), {"tp": 0, "fp": 2, "fn": 2}
        )

    def test_span_validation_rejects_a_split_utf8_scalar(self):
        docs = [{"text": "😀 한글"}, {"text": "다른 문서"}]
        queries = [{"document": 0}]
        run = {"samples": [{"query": 0, "hits": [[0, 1, 4]]}]}
        with self.assertRaises(UnicodeDecodeError):
            verify_run(run, docs, queries, [0])
        run["samples"][0]["hits"] = [[1, 0, 3]]
        with self.assertRaisesRegex(ValueError, "unexpected document"):
            verify_run(run, docs, queries, [0])

    def test_unsupported_compound_stays_out_of_schedule(self):
        analyzer = Adapter("test", "analyzed-lemma-pos", (), "python")
        queries = [
            {"query": "n:집 v:가다", "kind": "compound"},
            {"query": "집", "pos": "noun"},
        ]
        request, supported = prepare_workload(
            analyzer, [{"text": "집에 갔다"}], queries, 5, "mixed"
        )
        self.assertEqual(supported, [1])
        self.assertEqual(request["schedule"], [1] * 5)

    def test_trigram_update_deletes_old_candidate_and_short_queries_fall_back(self):
        with tempfile.TemporaryDirectory() as directory:
            connection = sqlite3.connect(Path(directory) / "test.db")
            try:
                sqlite_setup(connection, "trigram")
                with connection:
                    index_insert(connection, "trigram", 0, "도서관", ())
                    index_insert(connection, "trigram", 1, "도서", ())
                self.assertEqual(trigram_ids(connection, "도서관"), [0])
                self.assertEqual(trigram_ids(connection, "도서"), [0, 1])
                with connection:
                    index_delete(connection, "trigram", 0, "도서관")
                    index_insert(connection, "trigram", 0, "새 도서", ())
                self.assertEqual(trigram_ids(connection, "도서관"), [])
            finally:
                connection.close()

    def test_tail_percentiles_observe_sample_threshold(self):
        self.assertNotIn("p95", describe(list(range(99))))
        self.assertEqual(describe(list(range(100)))["p95"], 94)
        self.assertNotIn("p99", describe(list(range(999))))
        self.assertEqual(describe(list(range(1000)))["p99"], 989)


if __name__ == "__main__":
    unittest.main()
