import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import holdout_report as report

LOW = dict(risk="Low", status="complete", truncated=False)
HIGH = dict(LOW, risk="High")
CRITICAL = dict(LOW, risk="Critical", truncated=True)
TIMEOUT = dict(LOW, risk="Unknown", status="timeout")
ERROR = dict(TIMEOUT, status="invalid")
LABELS = {str(i): {"class": group, "family": str(i), "campaign": "one",
                   "language": "cs", "categories": ["test"]}
          for i, group in enumerate(("ordinary", "marketing", "classic", "no_link"))}
RUNS = {"rules": dict(zip(LABELS, (LOW, LOW, CRITICAL, LOW))),
        "A": dict(zip(LABELS, (HIGH, ERROR, TIMEOUT, HIGH)))}


class Reports(unittest.TestCase):
    def test_denominators(self):
        for metric in ("accuracy", "covered_accuracy", "coverage", "precision", "fpr", "recall", "f1"):
            self.assertIsNone(report.metrics([])[metric])
        only = report.metrics([(True, TIMEOUT), (False, ERROR)])
        self.assertIsNone(only["covered_accuracy"])
        self.assertEqual(only["coverage"]["value"], 0)
        self.assertEqual(only["accuracy"]["value"], .5)
        self.assertEqual(only["failures"]["invalid"], 1)
        self.assertEqual(only["missed_unknown"], 1)
        self.assertEqual(only["unknown"], 2)
        self.assertAlmostEqual(report.proportion(5, 10)["wilson95"][0], .236593, places=6)
        self.assertEqual(report.proportion(0, 3)["wilson95"][0], 0)
        self.assertEqual(report.proportion(3, 3)["wilson95"][1], 1)

    def test_coverage_and_simulation(self):
        data = report.evaluate(LABELS, RUNS)
        self.assertIsNone(data["differences_ab"])
        self.assertEqual(len(data["modes"]), 3)
        a = data["modes"]["A"]
        m = a["groups"]["all"]
        self.assertEqual(m["matrix"], [[1, 1], [1, 1]])
        self.assertEqual(m["failures"]["timeout"], 1)
        self.assertEqual(m["f1"], .5)
        self.assertEqual(m["coverage"]["value"], .5)
        self.assertEqual(a["error_ids"], {"fn": ["2"], "fp": ["0"]})
        self.assertEqual(a["simulated_per_10000"][0]["false_alerts"], 4995)
        self.assertEqual(a["simulated_per_10000"][1]["correct_alerts"], 50)
        group = data["modes"]["rules+A"]["groups"]
        self.assertEqual(group["truncated/True"]["tp"], 1)
        self.assertEqual(group["language/cs"]["tp"], 2)
        self.assertEqual(group["tag/test"]["unknown"], 1)
        self.assertEqual(group["family/2"]["tp"], 1)
        self.assertEqual(group["campaign/one"]["n"], 4)

    def test_comparison(self):
        b = dict(RUNS["A"], **{"0": CRITICAL, "3": LOW})
        data = report.evaluate(LABELS, dict(RUNS, B=b))
        self.assertEqual(len(data["modes"]), 5)
        self.assertEqual(data["differences_ab"], dict(alerts=["3"], risks=["0", "3"]))
        self.assertEqual(report.union(LOW, TIMEOUT), TIMEOUT)
        self.assertEqual(report.union(ERROR, CRITICAL), CRITICAL)

    def test_reject(self):
        for p in (dict(HIGH, status="error"), dict(TIMEOUT, status="complete"),
                  dict(LOW, truncated=0), dict(LOW, risk="Safe"), dict(LOW, body="")):
            with self.assertRaises(ValueError):
                report.validate(p)
        with self.assertRaises(ValueError):
            report.evaluate(LABELS, dict(RUNS, A={}))
        with self.assertRaises(ValueError):
            json.loads('{"A":1,"A":2}', object_pairs_hook=report.unique)

    def test_threshold(self):
        truth = {i: i < 5 for i in range(25)}
        scores = dict(enumerate([.9, .8, .7, .6, None, .8, .6] + [0]*18))
        result = report.dev_threshold(truth, scores, partition="dev")
        self.assertEqual(result, dict(threshold=.7, recall=.6, fpr=.05, tp=3, fp=1,
                                      meets_60=True, meets_90=False))
        with self.assertRaises(ValueError):
            report.dev_threshold(truth, scores, partition="test")
        for bad in (float("nan"), True, float("inf")):
            with self.assertRaises(ValueError):
                report.dev_threshold(truth, {**scores, 0: bad}, partition="dev")
        self.assertIsNone(report.dev_threshold(truth, dict.fromkeys(truth, 1), partition="dev"))

    def test_offline(self):
        with TemporaryDirectory() as tmp:
            labels, decisions = Path(tmp)/"labels", Path(tmp)/"decisions"
            labels.write_bytes(b"".join(report.holdout.encode(dict(id=k, **v)) for k,v in LABELS.items()))
            pins = {"test.jsonl": "a"*64, "test-labels.jsonl": report.holdout.digest(labels.read_bytes())}
            data = dict(config_sha256="b"*64, input_sha256="a"*64, runs=RUNS)
            decisions.write_bytes(report.holdout.encode(data))
            with patch.object(report.holdout, "source", return_value=json.dumps(dict(sha256=pins))):
                result = report.offline(labels, decisions, "b"*64)
                self.assertEqual(result["modes"]["A"]["groups"]["all"]["n"], 4)
                with self.assertRaises(ValueError):
                    report.offline(labels, decisions, "c"*64)
                labels.write_bytes(b"")
                with self.assertRaises(ValueError):
                    report.offline(labels, decisions, "b"*64)
