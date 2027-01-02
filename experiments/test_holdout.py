from collections import Counter
import json
from pathlib import Path
import tempfile
import unittest

import holdout as h


class FrozenChallenge(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rows = h.generate()
        cls.manifest, cls.files = h.build(cls.rows, h.excluded(None))

    def test_exact_frozen_inputs_and_disjoint_labels(self):
        self.assertEqual(h.encode(self.manifest), h.source("holdout-v2-manifest.json").encode())
        messages = [json.loads(l) for l in self.files["test.jsonl"].splitlines()]
        labels = [json.loads(l) for l in self.files["test-labels.jsonl"].splitlines()]
        self.assertEqual(len(messages), 1000)
        self.assertEqual(len({m["id"] for m in messages}), 1000)
        self.assertEqual([m["id"] for m in messages], [l["id"] for l in labels])
        self.assertTrue(all(set(m) == {"id"} | h.FIELDS for m in messages))
        self.assertTrue(all(set(l) == {"id"} | h.LABELS for l in labels))
        self.assertEqual(Counter(l["language"] for l in labels), dict(cs=700,en=200,sk=100))
        self.assertEqual(Counter(l["class"] for l in labels), h.SIZES)
        self.assertEqual(sum(l["class"] in h.RISK for l in labels), 300)
        self.assertEqual(sum(m["format"] == "html" for m in messages), 500)
        self.assertEqual(sum(len(h.parts(m)) == 42 for m in messages), 200)
        self.assertEqual({tag for l in labels for tag in l["categories"]}, set(h.TAGS))

    def test_loader_without_labels_rejects_modified_file(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            path = root / "test.jsonl"
            path.write_bytes(self.files["test.jsonl"])
            first = h.blind_inputs(root)
            self.assertEqual(first, h.blind_inputs(root))
            self.assertTrue(all(set(m) == h.FIELDS for _,m in first))
            with path.open("ab") as stream:
                stream.write(b" ")
            with self.assertRaisesRegex(ValueError, "Unexpected evaluation inputs"):
                h.blind_inputs(root)

    def test_leaks_and_malformed_input_fail_closed(self):
        key, message, label = self.rows[0]
        with self.assertRaisesRegex(ValueError, "Unblinded"):
            h.validate([(key, dict(message, family=label["family"]),label)], set())
        with self.assertRaisesRegex(ValueError, "duplicate ID"):
            h.validate([self.rows[0]] * 2, set())
        with self.assertRaisesRegex(ValueError, "Duplicate or leaked"):
            h.validate(self.rows, {h.words(h.parts(message)[1])})
        with self.assertRaisesRegex(ValueError, "Related sentence"):
            h.independent(h.words("one two three four five six seven eight"),
                          {h.words("one two three four five six seven eight nine")})
        with self.assertRaisesRegex(ValueError, "Length predicts"):
            h.length_audit({("ordinary","cs",2):70, ("classic","cs",8):30})
        for body in ("<p>First</p><p>https&#58;//site.invalid</p>",
                     "<p>First</p><p>user&#64;site.invalid</p>",
                     "<p>First</p><p><img></p>"):
            with self.assertRaises(ValueError):
                h.parts(dict(message, format="html", body=body))

    def test_rebuild_uses_pinned_exclusions_and_never_overwrites(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / "frozen"
            h.freeze(out, None)
            self.assertEqual(len(h.blind_inputs(out)), 1000)
            for name, blob in self.files.items():
                self.assertEqual((out / name).read_bytes(), blob)
            with self.assertRaises(FileExistsError):
                h.freeze(out, None)

    def test_invalid_prior_development_inputs_cannot_freeze(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "dev-labels.jsonl").write_bytes(b"{}")
            with self.assertRaisesRegex(ValueError, "pilot"):
                h.freeze(root / "output", root)
            self.assertFalse((root / "output").exists())
