from collections import Counter
import unittest

from project_ud_local_structure import project


class LocalStructureProjectionTest(unittest.TestCase):
    def test_projects_exact_ordinal_and_requires_matching_case(self) -> None:
        rows = [
            "1\t(\t(\tPUNCT\tss\t_\t2\tpunct\t_\t_",
            "2\t아이를\t아이+를\tNOUN\tncn+jco\t_\t4\tobj\t_\t_",
            "3\t본\t보+ㄴ\tVERB\tpvg+etm\t_\t4\tacl\t_\t_",
            "4\t사람이\t사람+이\tNOUN\tncn+jcs\t_\t6\tnsubj\t_\t_",
            "5\t사과가\t사과+가\tNOUN\tncn+jcc\t_\t6\tnsubj\t_\t_",
            "6\t되었다\t되+었+다\tVERB\tpvg+ep+ef\t_\t0\troot\t_\t_",
            "7\t)\t)\tPUNCT\tss\t_\t6\tpunct\t_\t_",
        ]
        counts: Counter[str] = Counter()
        edges, roles = project(
            "(아이를 본 사람이 사과가 되었다)", [row.split("\t") for row in rows], counts
        )
        self.assertEqual(edges, ["AdnominalHead:2>3", "NominativePredicate:3>5"])
        self.assertEqual(
            roles, ["1:Object", "2:Adnominal", "3:Subject", "4:Nominal", "5:Final"]
        )
        self.assertEqual(counts["unaligned_nonpunctuation_tokens"], 0)
