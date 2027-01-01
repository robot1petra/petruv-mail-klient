import tempfile
import unittest
from pathlib import Path
from corpus import encode, freeze
from synthetic import generate
from report import MODES, report, index

class Replay(unittest.TestCase):
    def test_end_to_end(self):
        with tempfile.TemporaryDirectory() as root:
            data=Path(root)/"dataset"
            splits=generate()
            freeze(splits,data)
            rows=b"".join(encode(dict(id=x["id"],risk="Unknown",status="timeout",truncated=False))
                          for x in splits["test"])
            for name in MODES:
                (Path(root)/(name+".jsonl")).write_bytes(rows)
            out=report(data,Path(root))
            for name in MODES:
                stats=out["results"][name]["all"]
                self.assertEqual((stats["fn"],stats["timeout"]),(300,1000))
            with self.assertRaises(ValueError):
                index(rows+rows)
            with self.assertRaises(ValueError):
                index(b'{"id":"a","id":"b"}')
            (data/"test-labels.jsonl").write_bytes(b"")
            with self.assertRaises(ValueError):
                report(data,Path(root))
