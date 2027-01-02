import json
from pathlib import Path
import tempfile
import unittest

import contrast_dev as dev


class ContrastTest(unittest.TestCase):
    def test_pilot_rejects_modified_file_before_parsing(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            (folder / "dev-labels.jsonl").write_bytes(b"{}")
            with self.assertRaisesRegex(ValueError, "Unexpected synthetic pilot"):
                dev.pilot(folder)

    def test_score_validation(self):
        tail = dev.Case("login", "cs", True, True, "tail")
        row = [3, 0, 0.1, 0.2, 0.3, 0.4, 0.5]
        self.assertEqual(dev.checked(json.dumps([row]).encode(), [tail]), [row])
        for bad in ([1, *row[1:]], [True, *row[1:]], row[:-1], [*row[:-1], None],
                    [*row[:-1], False], [*row[:-1], float("nan")], [*row[:-1], 3]):
            with self.assertRaises(ValueError):
                dev.checked(json.dumps([bad]).encode(), [tail])

    def test_no_long_or_pilot_leakage(self):
        paired = dev.cases()
        pilot = [dev.Case(str(i), "en", risk, False, f"{i}-{risk}")
                 for i in range(3) for risk in (True, False)]
        controls = paired + pilot

        def row(c):
            if c in pilot:
                score = 0.4 if c.positive else 0.2
            elif c.long or c.topic == "fear":
                score = -1 if c.positive else 1
            else:
                score = 0.6 if c.positive else 0.1
            return [3, *([score] * len(dev.METHODS))]

        scores = [row(c) for c in controls]
        results = dev.compare(controls, scores, set(paired))
        for method in dev.METHODS:
            result = results[method]
            self.assertEqual(result["short"]["ordering"], dict(correct=42, tied=0, reversed=3))
            self.assertEqual(result["short"]["thresholds"]["fear"], 0.6)
            self.assertEqual(result["long"]["thresholds"], result["short"]["thresholds"])
            self.assertEqual(result["pilot"]["total"]["tp"], 3)
            self.assertEqual(result["short_to_pilot"]["total"]["tp"], 0)
            self.assertEqual(result["short_to_pilot"]["total"]["unknown"], 6)
        self.assertEqual(results["A0"]["pilot_fixed"]["total"]["fp"], 3)
        with self.assertRaises(ValueError):
            dev.compare(controls + [pilot[0]], scores + [scores[-1]], set(paired))
