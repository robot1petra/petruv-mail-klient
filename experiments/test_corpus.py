from pathlib import Path
import unittest
import json
import tempfile
from corpus import validate, freeze, POSITIVE
from synthetic import generate

class Batch(unittest.TestCase):
    def test_blind_replay(self):
        splits=generate()
        distribution=validate(splits)
        self.assertEqual(sum(v for (c,l),v in distribution.items() if c in POSITIVE),300)
        with tempfile.TemporaryDirectory() as directory:
            first=Path(directory)/"first"
            manifest=freeze(splits,first)
            self.assertEqual(manifest,freeze(generate(),Path(directory)/"repeat"))
            self.assertEqual(manifest,json.loads(Path(__file__).with_name("rehearsal-manifest.json").read_text()))
            blind=[json.loads(line) for line in (first/"test.jsonl").read_text(encoding="utf-8").splitlines()]
            self.assertEqual(len(blind),1000)
            self.assertTrue(all(not {"class","language","campaign","family","categories"}.intersection(row) for row in blind))
            self.assertEqual({row["format"] for row in blind},{"text","html"})
    def test_corruption(self):
        for key in ["family","campaign","id","body","language","html","url"]:
            splits=generate()
            row=splits["test"][0]
            other=splits["dev"][0]
            if key in {"family","campaign","id"}:
                row[key]=other[key]
            if key=="body":
                row["input"]["body"]=other["input"]["body"]
            if key=="language":
                row["language"]="en"
            if key=="html":
                row["input"].update(format="html",body="<img>")
            if key=="url":
                row["input"]["body"]="https://example.invalid"
            with self.assertRaises(ValueError,msg=key):
                validate(splits)
if __name__=="__main__":
    unittest.main()
