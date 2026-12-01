import csv
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unicodedata import normalize

from nikl_frames import FRAME_COLUMNS, FrameSlot, load_frames, parse_pattern


class PredicateFramesTests(unittest.TestCase):
    def test_parses_slots_and_explicit_optionality(self):
        pattern = parse_pattern("1이 (2에/에게) 3-고/-도록 4를 권하다", "권하다")
        self.assertEqual(
            pattern.slots,
            (
                FrameSlot(1, ("이",), False),
                FrameSlot(2, ("에", "에게"), True),
                FrameSlot(3, ("-고", "-도록"), False),
                FrameSlot(4, ("를",), False),
            ),
        )
        self.assertFalse(pattern.unresolved)

    def test_retains_unparsed_text_and_uses_normalization_for_parsing(self):
        raw = normalize("NFD", "1이 2(?) 걸다")
        pattern = parse_pattern(raw, "걸다")
        self.assertEqual(pattern.original, raw)
        self.assertEqual(pattern.slots, (FrameSlot(1, ("이",), False),))
        self.assertEqual(pattern.unresolved, ("2(?)",))
        self.assertTrue(parse_pattern("1이 2를 익히어", "익히다").unresolved)

    def test_index_preserves_homonyms_and_auxiliary_notes(self):
        with TemporaryDirectory() as directory:
            resource = Path(directory) / "frames.tsv"
            with resource.open("w", encoding="utf-8", newline="") as stream:
                writer = csv.writer(stream, delimiter="\t")
                writer.writerow(FRAME_COLUMNS)
                writer.writerows((
                    ("보다", "VV", "krdict", "동사", "100", "1", "", '["1이 2를 보다"]', "[]", "[]"),
                    ("보다", "VV", "krdict", "동사", "101", "1", "", "[]", "[]", "[]"),
                    ("보다", "VX", "krdict", "보조 동사", "102", "1", "", "[]", "[]", '["-어 보다"]'),
                ))
            index = load_frames(resource)
            self.assertEqual(tuple(record.entry_id for record in index["보다", "VV"]), ("100", "101"))
            self.assertEqual(index["보다", "VX"][0].usage_notes, ("-어 보다",))
            self.assertNotIn(("보다", "VA"), index)

    def test_invalid_marker_array_fails_at_the_resource_boundary(self):
        with TemporaryDirectory() as directory:
            resource = Path(directory) / "frames.tsv"
            with resource.open("w", encoding="utf-8", newline="") as stream:
                writer = csv.writer(stream, delimiter="\t")
                writer.writerow(FRAME_COLUMNS)
                writer.writerow(("보다", "VV", "krdict", "동사", "100", "1", "", "[true]", "[]", "[]"))
            with self.assertRaisesRegex(ValueError, r"frames\.tsv:2: .*문자열 배열"):
                load_frames(resource)
