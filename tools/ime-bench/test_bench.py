import json
import tempfile
import unittest
from pathlib import Path

from bench import distance, read_log, score, roman
from report import report


class Scoring(unittest.TestCase):
    def test_accepted_variants(self):
        row = ("a", "はし", "", "", ["橋", "はし"], "hashi")
        data = dict(candidates=["はし"], failure=None, us=7)
        result = score(row, data, True)
        self.assertTrue(result["hit"])
        self.assertIsNone(result["top5"])
        self.assertEqual(distance("京駅", "京都駅"), 1)
        data.update(reading="はし", candidates=["箸", "橋"])
        self.assertTrue(score(row, data, False)["top5"])
        data.update(reading="は")
        self.assertEqual(score(row, data, False)["invalid"], "reading")

    def test_pairing_and_resume(self):
        meta = dict(engine="a", os="x", dataset="same", suite="s", protocol=1, adapter="x")
        row = dict(i=0, group="test", hit=True, top5=None, edits=0, size=2)
        with tempfile.TemporaryDirectory() as folder:
            a, b = Path(folder)/"a", Path(folder)/"b"
            a.write_text(json.dumps(meta)+"\n")
            self.assertEqual(read_log(a, meta), [])
            a.write_text(json.dumps(meta)+"\n"+json.dumps(row))
            b.write_text(json.dumps(meta)+"\n"+json.dumps(dict(i=0,group="test",invalid="composition")))
            self.assertNotIn("100.0%", report(a,b))
            meta["dataset"]="other"
            with self.assertRaises(ValueError):
                read_log(a,meta)
            b.write_text(json.dumps(meta))
            with self.assertRaises(ValueError):
                report(a,b)

    def test_limits(self):
        table={"あ":"a"}
        self.assertIsNone(roman("あ"*97,table))
        self.assertIsNone(roman("（",table))
        self.assertEqual(roman("あ"*96,table),"a"*96)


if __name__ == "__main__":
    unittest.main()
