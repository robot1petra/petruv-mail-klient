import json
import unittest
from pathlib import Path

import context_dev as dev


class ContextTest(unittest.TestCase):
    def test_controls(self):
        controls = dev.cases()
        self.assertEqual(len(set(controls)), 180)
        for tag in dev.TAGS:
            for lang in dev.FILLER:
                group = [c for c in controls if c.topic == tag and c.lang == lang]
                self.assertEqual(len(group), 4)
                self.assertEqual(len({tuple(c.text.splitlines()[:2]) for c in group}), 1)
                for label in (True, False):
                    self.assertEqual(len({c.text.splitlines()[-1] for c in group
                                          if c.positive == label}), 1)

    def test_threshold(self):
        src = Path(__file__).resolve().parents[1] / "src/ui/minilm.rs"
        self.assertIn(f"const THRESHOLD: f64 = {dev.A0};", src.read_text(encoding="utf8"))
        scores = {c: 0.6 if c.positive else 0.1 for c in dev.cases()}
        for c in scores:
            if c.topic == "fear" or c.long:
                scores[c] = 0 if c.positive else 1
        self.assertEqual(dev.calibrate(scores, "fear"), 0.6)
        negatives = [c for c in scores if c.topic != "fear" and not c.positive and not c.long]
        for c in negatives[:2]:
            scores[c] = 0.6
        self.assertEqual(dev.calibrate(scores, "fear"), 0.6)
        scores[negatives[2]] = 0.6
        self.assertIsNone(dev.calibrate(scores, "fear"))

    def test_abstention(self):
        cases = dev.cases()
        self.assertIsNone(dev.proportion(0, 0))
        result = dev.metrics({c: None for c in cases})
        self.assertIsNone(result["accuracy"])
        self.assertIsNone(result["precision"])
        self.assertEqual(result["unknown"], 180)
        self.assertEqual(result["operational_misses"], 90)
        self.assertEqual(result["recall"][0], 0)
        self.assertEqual(result["coverage"][0], 0)
        self.assertEqual(dev.proportion(5, 10), [0.5, 0.236593, 0.763407])

    def test_comparison(self):
        cases = dev.cases()
        rows = [[[0, dev.A0 if c.positive else -1, n] for n in
                 ([6, 6, 3, 3] if c.long else [3, 3, 1, 1])] for c in cases]
        dev.checked(json.dumps(rows).encode(), cases)
        methods = dev.report(cases, rows, "int8")["methods"]
        for method in methods.values():
            for kind in ("short", "long"):
                total = method[kind]["total"]
                self.assertEqual(total["tp"], 45)
                self.assertEqual(total["tn"], 45)
                self.assertEqual(total["simulated_per_10000"]["10"], [10, 0])
                self.assertEqual(method[kind]["changed"], [])

    def test_malformed(self):
        case = next(c for c in dev.cases() if not c.long)
        for entry in ([True, 0, 3], [15, 0, 3], [1, False, 3], [1, float("nan"), 3],
                      [1, 0, 2], [1, 3, 3], None):
            with self.assertRaises(ValueError):
                dev.checked(json.dumps([[entry, [1, 0, 3], [1, 0, 1], [1, 0, 1]]]).encode(),
                            [case])
