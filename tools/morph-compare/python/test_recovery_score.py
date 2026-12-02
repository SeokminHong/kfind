import unittest

from recovery.score import case_details, evaluate


class RecoveryScoreTest(unittest.TestCase):
    def test_tracks_recovered_and_new_misses_even_when_total_recall_stays_equal(self):
        cases = [
            {
                "id": ident,
                "text": "가나다",
                "expected": expected,
                "gold_byte_start": 3 if expected else None,
                "gold_byte_end": 6 if expected else None,
            }
            for ident, expected in (("lost", True), ("recovered", True), ("negative", False))
        ]
        gold = {"byte_start": 3, "byte_end": 6}
        partial = {"byte_start": 3, "byte_end": 9}
        before = {
            "lost": {"spans": [gold]},
            "recovered": {"spans": []},
            "negative": {"spans": []},
        }
        after = {
            "lost": {"spans": []},
            "recovered": {
                "spans": [partial],
                "recoveries": [{"span": partial, "rule_id": "test-edit"}],
            },
            "negative": {"spans": []},
        }

        scores = evaluate(cases, before, after, overlap=True)
        self.assertEqual(scores["transitions"], {"tp_to_fn": 1, "fn_to_tp": 1, "tn_to_tn": 1})
        self.assertEqual(scores["raw"]["candidate"]["recall"]["rate"], 0.5)
        self.assertEqual(scores["raw"]["candidate"]["exact_span_recall"]["rate"], 0)
        self.assertEqual(evaluate(cases, before, after, overlap=False)["transitions"]["fn_to_fn"], 1)
        self.assertEqual(
            [(row["id"], row["candidate_outcome"], row["exact_span_missing"])
             for row in case_details(cases, before, after, overlap=True)],
            [("lost", "fn", True), ("recovered", "tp", True)],
        )


if __name__ == "__main__":
    unittest.main()
