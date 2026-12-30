"""Local protocol and scoring tests. These never launch a system input method."""
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from types import SimpleNamespace

from bench import APPLE, digest
from paired_writing import (Event, POLICIES, apple, apple_step, index_row, manifest, path_for,
                            requests, validate_apple)
from paired_writing_report import (after_one_pick, checked, compare_replay, comparison, coverage,
                                   observations)


def sample(book="one", prefix="川に\n", previous=0):
    return Event(book, prefix, "hashi", "はし", "橋", True, previous)


def native(i, rank, confirm):
    return dict(i=i, rank=rank, pre="reading", seen=rank or 1, commit=confirm and rank > 0,
                returns=2 if confirm and rank else 0)


class PairedWriting(unittest.TestCase):
    def test_ruby_enters_next_request_with_byte_offsets(self):
        events = [sample(), sample(prefix="川に\n橋。", previous=1)]
        first, second = map(json.loads, requests(enumerate(events)))
        self.assertEqual(first[-1], [])
        self.assertEqual(first[2], "川に\n")
        self.assertEqual(second[-1], [[7, 10, "はし"]])
        self.assertEqual(json.loads(next(requests(enumerate([sample("two")]))))[-1], [])

    def test_coverage_keeps_zero_as_a_miss_for_both_engines(self):
        group = [dict(apple=a, confirmed=b) for a, b in [(1, 1), (0, 0), (5, 0), (7, 4)]]
        self.assertEqual(coverage(group, 1), [1, 1, 0, 0, 3])
        self.assertEqual(coverage(group, 5), [5, 1, 1, 1, 1])
        self.assertEqual(coverage(group, 10), [10, 2, 1, 0, 1])

    def test_prior_exposure_is_strict_and_book_scoped(self):
        rows = [sample(), sample(prefix="川に\n橋。", previous=1), sample("two")]
        runs = {"apple-probe": [native(i, 0, False) for i in range(3)],
                "apple-confirm": [native(0, 3, True), native(1, 1, True), native(2, 0, True)],
                "nihime": [dict.fromkeys(POLICIES, r) for r in (1, 1, 0)]}
        first, second, third = list(observations(rows, runs))
        self.assertEqual(first[2], {"new"})
        self.assertEqual(second[2], {"repeat", "apple", "confirmed", "apple_corrected", "apple_next"})
        self.assertEqual(third[2], set())
        self.assertEqual(comparison([r[1] for r in (first, second, third)], "probe", "apple"),
                         [3, 0, 1, 1, 0, "+33.33"])

    def test_one_pick_audit_includes_competing_spellings_but_resets_each_book(self):
        first = sample(prefix="川に")
        other = Event("one", "筆で", "hashi", "はし", "箸", True, 0)
        points = [(e, {"confirmed": rank}, set()) for e, rank in
                  [(first, 3), (other, 0), (first, 2), (other, 1),
                   (sample("two", prefix="橋に"), 1), (sample("two", prefix="そこに"), 2)]]
        self.assertEqual(list(after_one_pick(points)), [(False, 0), (True, 2)])

    def test_next_repeat_is_counted_only_once_per_document_pair(self):
        rows = [sample(previous=i) for i in range(4)]
        runs = {"apple-probe": [native(i, 0, False) for i in range(4)],
                "apple-confirm": [native(i, r, True) for i, r in enumerate((2, 2, 1, 1))],
                "nihime": [dict.fromkeys(POLICIES, r) for r in (1, 3, 2, 1)]}
        flags = [f for _, _, f in observations(rows, runs)]
        self.assertEqual([i for i, f in enumerate(flags) if "apple_next" in f], [1])
        self.assertEqual([i for i, f in enumerate(flags) if "confirmed_next" in f], [2])
        self.assertIn("apple_corrected", flags[3])
        self.assertIn("confirmed_corrected", flags[3])

    def test_unverified_return_keeps_score_but_never_establishes_exposure(self):
        rows = [sample(), sample(prefix="川に\n橋。", previous=1)]
        unknown = dict(i=0, rank=1, pre="unknown", seen=1, commit=None, unverified=True, returns=1)
        validate_apple(unknown, 0, True)
        with self.assertRaises(ValueError):
            validate_apple(dict(unknown, unverified=False), 0, True)
        runs = {"apple-probe": [native(i, 1, False) for i in range(2)],
                "apple-confirm": [unknown, native(1, 1, True)],
                "nihime": [dict.fromkeys(POLICIES, 1) for _ in rows]}
        first, second = list(observations(rows, runs))
        self.assertEqual(first[1]["apple"], 1)
        self.assertNotIn("apple", second[2])
        self.assertEqual(second[2], {"confirmed", "repeat"})

    def test_only_journalled_return_can_confirm(self):
        proc = SimpleNamespace(stdin=io.BytesIO())
        with tempfile.TemporaryDirectory() as tmp:
            pending = Path(tmp) / "test.pending"
            expected = native(0, 2, True)

            def replies(proc, i):
                if not pending.exists():
                    return dict(ready=i, rank=2, pre="reading", seen=2)
                self.assertEqual(json.loads(pending.read_text()), dict(i=i, rank=2, pre="reading", seen=2))
                self.assertTrue(proc.stdin.getvalue().endswith(b"return 0\n"))
                return expected

            with (Path(tmp)/"run").open("w+") as log, patch(
                    "paired_writing.receive", side_effect=replies):
                result = apple_step(proc, log, pending, 0, sample(), True)
                self.assertTrue(result["commit"])
                self.assertFalse(pending.exists())
                log.seek(0)
                self.assertFalse({"keys", "gold", "reading", "prefix"} & json.loads(log.read()).keys())

    def test_probe_never_acknowledges_and_failed_return_blocks_retry(self):
        with tempfile.TemporaryDirectory() as tmp:
            pending = Path(tmp) / "test.pending"
            proc = SimpleNamespace(stdin=io.BytesIO())
            with (Path(tmp)/"run").open("w+") as log:
                with patch("paired_writing.receive", return_value=dict(ready=0, rank=1, pre="reading", seen=1)):
                    with self.assertRaises(ValueError):
                        apple_step(proc, log, pending, 0, sample(), False)
                self.assertNotIn(b"return 0\n", proc.stdin.getvalue())
                with patch("paired_writing.receive", side_effect=[dict(ready=0, rank=1, pre="reading", seen=1), TimeoutError()]):
                    with self.assertRaises(TimeoutError):
                        apple_step(proc, log, pending, 0, sample(), True)
                self.assertTrue(pending.exists())
                self.assertEqual(log.tell(), 0)

    def test_bad_observation_never_authorizes_return(self):
        with tempfile.TemporaryDirectory() as tmp:
            pending = Path(tmp) / "test.pending"
            proc = SimpleNamespace(stdin=io.BytesIO())
            with (Path(tmp)/"run").open("w+") as log, patch(
                    "paired_writing.receive", return_value=dict(ready=0, rank=2, pre="reading", seen=3)):
                with self.assertRaisesRegex(ValueError, "unexpected confirmation"):
                    apple_step(proc, log, pending, 0, sample(), True)
                self.assertNotIn(b"return 0\n", proc.stdin.getvalue())
                self.assertFalse(pending.exists())

    def test_no_silent_confirmation_or_out_of_budget_rank(self):
        validate_apple(native(0, 0, True), 0, True)
        for row in [native(0, 11, True), native(0, 1, False), native(1, 1, True),
                    dict(native(0, 0, True), commit=True)]:
            with self.assertRaises(ValueError):
                validate_apple(row, 0, True)
        with tempfile.TemporaryDirectory() as tmp:
            args = SimpleNamespace(engine="apple-confirm", label="case", folder=Path(tmp),
                                   host=Path(__file__), probe_host=None, limit=1, commit_correct=False)
            with self.assertRaisesRegex(ValueError, "commit-correct"):
                apple(args, [sample()])
            args.commit_correct = True
            with self.assertRaisesRegex(ValueError, "baseline"):
                apple(args, [sample()])

    def test_resume_skips_durable_rows_and_refuses_unresolved_return(self):
        rows = [sample(), sample(prefix="川に\n橋。", previous=1)]
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            args = SimpleNamespace(engine="apple-confirm", label="a", folder=folder,
                                   host=Path(__file__), probe_host=None, limit=2, commit_correct=True)
            meta = dict(manifest(rows), adapter=digest(args.host.read_bytes()), source=APPLE)
            for engine in ("apple-probe", "apple-confirm"):
                path = path_for(folder, "a", engine)
                count = 2 if engine == "apple-probe" else 1
                data = [dict(meta, engine=engine)]
                if engine == "apple-confirm":
                    data[0]["probe_adapter"] = meta["adapter"]
                data += [dict(index_row(i, rows[i]), **native(i, 1, count == 1))
                         for i in range(count)]
                path.write_text("".join(json.dumps(item) + "\n" for item in data))
            marker = path.with_suffix(".pending")
            marker.write_text(json.dumps(dict(i=0, rank=1)))
            with patch("paired_writing.apple_batch") as batch, patch("builtins.print"):
                apple(args, rows)
                self.assertEqual(len(batch.call_args.args[2]), 1)
                self.assertFalse(marker.exists())
                marker.write_text(json.dumps(dict(i=1, rank=1)))
                with self.assertRaisesRegex(ValueError, "unresolved"):
                    apple(args, rows)
                self.assertEqual(batch.call_count, 1)
                marker.unlink()
                header, point = path.read_text().splitlines()
                path.write_text(header + "\n" + json.dumps(dict(json.loads(point), pos=0)) + "\n")
                with self.assertRaisesRegex(ValueError, "wrong event"):
                    apple(args, rows)
                self.assertEqual(batch.call_count, 1)

    def test_revision_reuses_existing_apple_and_freezes_original_slices(self):
        rows = [sample(), sample(prefix="川に\n橋を", previous=1)]
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)

            def write(label, engine, data, resource="model"):
                header = dict(manifest(rows), engine=engine, adapter="a", source=APPLE,
                              probe_adapter="a", resources={"model": resource})
                log = [header] + [dict(index_row(i, rows[i]), **item) for i, item in enumerate(data)]
                path_for(folder, label, engine).write_text("".join(json.dumps(r) + "\n" for r in log))

            write("old", "apple-probe", [native(i, 0, False) for i in range(2)])
            write("old", "apple-confirm", [native(0, 2, True), native(1, 1, True)])
            before = [dict.fromkeys(POLICIES, 2) for _ in rows]
            after = [dict(point, confirmed=1) for point in before]
            write("old", "nihime", before)
            write("new", "nihime", after)
            meta, runs = checked(folder, "old", rows, "new")
            report = compare_replay(meta, runs, rows)
            # The new run would have no lower selection. Membership must stay fixed.
            self.assertIn("| Next after first shared correction | 1 | 0 | 1 | 1 | 0 | +100.00 | 1 |", report)
            self.assertFalse(path_for(folder, "new", "apple-confirm").exists())
            write("new", "nihime", after, "changed")
            with self.assertRaisesRegex(ValueError, "different Nihime resources"):
                checked(folder, "old", rows, "new")
            after[0]["base"] = 3
            write("new", "nihime", after)
            with self.assertRaisesRegex(ValueError, "changed non-confirmation control"):
                checked(folder, "old", rows, "new")

    def test_report_rejects_wrong_position_and_partial_inputs(self):
        rows = [sample()]
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            for engine in ("apple-probe", "apple-confirm", "nihime"):
                meta = dict(manifest(rows), engine=engine, adapter="sample", source=APPLE)
                if engine == "apple-confirm":
                    meta["probe_adapter"] = meta["adapter"]
                row = index_row(0, rows[0])
                if engine == "nihime":
                    row.update(dict.fromkeys(POLICIES, 1))
                else:
                    row.update(native(0, 1, engine == "apple-confirm"))
                path = path_for(folder, "a", engine)
                path.write_text(json.dumps(meta) + "\n" + json.dumps(row) + "\n")
            checked(folder, "a", rows)
            path.write_text(json.dumps(meta) + "\n" + json.dumps(dict(row, pos=0)) + "\n")
            with self.assertRaisesRegex(ValueError, "wrong event"):
                checked(folder, "a", rows)
            path.write_text(json.dumps(meta) + "\n")
            with self.assertRaisesRegex(ValueError, "incomplete"):
                checked(folder, "a", rows)


if __name__ == "__main__":
    unittest.main()
