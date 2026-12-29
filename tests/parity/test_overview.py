"""The parity overview holds: docs/PARITY.md is what docs/parity.json renders, every row
cites both sides (or says what is absent), every must-match row carries a test or says
"untested", and the nucula golden transcripts are what they say they are.

Stdlib only, as CI runs it:  python3 -m unittest discover -s tests/parity -v
"""
import copy
import importlib.util
import json
import re
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / "tools" / "parity_overview.py"
GOLDEN = ROOT / "tests" / "parity" / "golden" / "nucula"

spec = importlib.util.spec_from_file_location("parity_overview", TOOL)
po = importlib.util.module_from_spec(spec)
spec.loader.exec_module(po)


def golden_body(name: str) -> list[str]:
    return [l for l in (GOLDEN / f"{name}.txt").read_text().splitlines() if not l.startswith("#")]


class TestOverview(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.data = json.loads(po.DATA.read_text())
        cls.rows = po.validate(cls.data)

    def test_rendered_file_is_what_the_data_renders(self):
        rc = subprocess.run([sys.executable, str(TOOL), "--check"], capture_output=True, text=True)
        self.assertEqual(rc.returncode, 0, rc.stderr)

    def test_counts_sum_to_the_rows(self):
        counts = json.loads(subprocess.run([sys.executable, str(TOOL), "--counts"],
                                           capture_output=True, text=True, check=True).stdout)
        self.assertEqual(sum(counts[c] for c in po.CLASSES), counts["total"])
        self.assertEqual(counts["total"], len(self.rows))
        self.assertIn("## Counts", po.OUT.read_text())

    def test_every_row_cites_both_sides_or_names_the_absence(self):
        for row in self.rows:
            self.assertTrue(row["evidence"]["nucula"] or row["evidence"].get("nucula_absence"), row["id"])
            self.assertTrue(row["evidence"]["micronuts"] or row["evidence"].get("absence"), row["id"])

    def test_every_must_match_row_carries_a_test_or_says_untested(self):
        for row in self.rows:
            if row["class"] == "must-match":
                self.assertTrue(row["test"] == po.UNTESTED or po.CITE_TEST.match(row["test"] or ""), row["id"])

    def test_a_row_without_a_class_is_refused(self):
        bad = copy.deepcopy(self.data)
        del bad["rows"][0]["class"]
        with self.assertRaises(po.RowError):
            po.validate(bad)

    def test_a_row_without_citations_is_refused(self):
        bad = copy.deepcopy(self.data)
        bad["rows"][0]["evidence"]["nucula"] = []
        with self.assertRaises(po.RowError):
            po.validate(bad)

    def test_a_malformed_citation_is_refused(self):
        bad = copy.deepcopy(self.data)
        bad["rows"][0]["evidence"]["nucula"] = ["main/console.cpp"]  # no repo, no line
        with self.assertRaises(po.RowError):
            po.validate(bad)

    def test_a_must_match_row_without_a_test_is_refused(self):
        bad = copy.deepcopy(self.data)
        row = next(r for r in bad["rows"] if r["class"] == "must-match")
        row["test"] = ""
        with self.assertRaises(po.RowError):
            po.validate(bad)

    def test_every_golden_citation_exists(self):
        for row in self.rows:
            for g in row.get("golden", []):
                self.assertTrue((ROOT / g).is_file(), f"{row['id']}: {g}")


class TestGolden(unittest.TestCase):
    def test_every_transcript_carries_its_provenance(self):
        files = sorted(GOLDEN.glob("*.txt"))
        self.assertGreaterEqual(len(files), 15)
        for f in files:
            text = f.read_text()
            self.assertTrue(text.startswith("# PROVENANCE\n"), f.name)
            self.assertIn("Amperstrand/nucula main f6ebeabe", text)
            self.assertIn("NUCULA_BOARD_NUCULAPCB", text)
            self.assertIn("#   source:", text)

    def test_timestamps_are_stripped_and_tokens_redacted(self):
        idf = re.compile(r"^(nucula> )?[EWIDV] \(\d+\) ")
        for f in GOLDEN.glob("*.txt"):
            for line in f.read_text().splitlines():
                self.assertNotRegex(line, idf, f"{f.name}: {line}")
                self.assertNotRegex(line, r"cashu[AB][A-Za-z0-9_-]{40,}", f"{f.name}: unredacted token")

    def test_balance_transcript_is_the_1_4_16_split_of_21(self):
        amounts = [int(m.group(1)) for l in golden_body("balance")
                   if (m := re.match(r"^\s*(\d+) sat\s", l))]
        self.assertEqual(amounts, [1, 4, 16])
        self.assertIn("total: 21 sat", golden_body("balance"))

    def test_nfc_transcript_records_the_payment(self):
        body = golden_body("nfc-request")
        self.assertIn("nucula> nfc request 21", body)
        self.assertTrue(any(re.search(r"(^|nucula> )I nfc: creq: creqA", l) for l in body))
        self.assertTrue(any(l.startswith("I wallet: swap: 3 inputs -> 3 new + 0 change") for l in body))
        self.assertIn("NFC payment received: 21 sat", body)

    def test_status_transcript_shows_both_keyset_id_forms(self):
        words = " ".join(golden_body("status")).split()
        self.assertIn("0022e025867793d1", words)
        self.assertEqual(sum(1 for w in words if len(w) == 66 and w.startswith("01")), 3)


if __name__ == "__main__":
    unittest.main()
