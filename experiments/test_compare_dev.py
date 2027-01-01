from pathlib import Path
import tempfile
import unittest
from compare_dev import combine,parse,prediction,read_b,read_a
from corpus import digest,encode
from technical_pilot import pinned

class Compare(unittest.TestCase):
    def test_independent_signal_and_failure(self):
        failed=prediction("Unknown",True,"timeout")
        self.assertEqual(combine(prediction("Low"),failed),failed)
        self.assertEqual(combine(prediction("High"),failed),prediction("High",True))
        self.assertEqual(combine(prediction("Critical"),prediction("High")),prediction("Critical"))
        self.assertEqual(combine(prediction("High"),prediction("Critical")),prediction("Critical"))
        self.assertEqual(combine(prediction("Low"),prediction("Medium")),prediction("Medium"))

    def test_duplicate(self):
        with self.assertRaises(ValueError):
            parse(b'{"id":"a","id":"b"}')

    def test_dev_only(self):
        with self.assertRaises(ValueError):
            pinned(Path("."),"test.jsonl")

    def test_missing_extra_or_swapped_batch(self):
        texts={str(n):"test" for n in range(43)}
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            (root/"inputs.sha256").write_text(digest(encode(texts)),encoding="ascii")
            def write(start,keys):
                row=dict(prediction("Low"),input_ms=1,generation_ms=2)
                (root/f"batch-{start}.json").write_bytes(encode(dict(stats={},results={k:row for k in keys})))
            write(0,list(texts)[:42])
            with self.assertRaises(ValueError):
                read_b(root,texts)
            write(42,["0"])
            with self.assertRaises(ValueError):
                read_b(root,texts)
            write(42,["42"])
            predictions,times=read_b(root,texts)
            self.assertEqual(len(predictions),43)
            self.assertEqual(times["p95_ms"],3)
            write(84,["42"])
            with self.assertRaises(ValueError):
                read_b(root,texts)

    def test_duplicate_a(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            raw=encode(dict(id="x",margins={str(n):0 for n in range(15)}))*2
            (root/"scores.jsonl").write_bytes(raw)
            (root/"report.json").write_bytes(encode(dict(scores_sha256=digest(raw),
                partition="dev",variant="int8",rehearsal_only=True)))
            with self.assertRaises(ValueError):
                read_a(root,{"x":{}})
