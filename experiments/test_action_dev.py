import unittest
from unittest.mock import patch

import action_dev as experiment
import action_worker as worker


class ActionTest(unittest.TestCase):
    def test_pinned_balanced_references_and_synthetic_controls(self):
        pairs = worker.actions()
        self.assertEqual(len(pairs), 45)
        self.assertEqual(len({s.casefold() for pair in pairs for s in pair}), 90)
        items, paired = experiment.controls(None)
        self.assertEqual(len(items), 180)
        self.assertEqual(set(items), paired)
        self.assertEqual(sum(not c.long and c.positive for c in items), 45)

    def test_modified_bank_and_literal_overlap_are_rejected(self):
        with patch.object(worker, "PIN", "0" * 64):
            with self.assertRaisesRegex(ValueError, "Unexpected action"):
                experiment.controls(None)
        end = experiment.dev.cases()[0].text.splitlines()[-1]
        with patch.object(experiment, "actions", return_value=[(end.upper(), "other")]):
            with self.assertRaisesRegex(ValueError, "overlaps"):
                experiment.controls(None)

    def test_layout_changes_preserve_words_and_use_original_cutoffs(self):
        items, paired = experiment.controls(None)
        short, variants = experiment.layouts(items)
        self.assertEqual(len(variants), 180)
        for i, v in enumerate(variants):
            c = short[i // 2]
            self.assertEqual(c.text.split(), v.text.split())
            self.assertEqual((c.topic, c.lang, c.positive), (v.topic, v.lang, v.positive))
        n = len(experiment.METHODS)
        rows = [[3] + [float(c.positive)] * n for c in items]
        result = experiment.dev.compare(items, rows, paired, experiment.METHODS)
        samples = [[3] + [0.5 * c.positive] * n for c in variants]
        original = dict(zip(items, rows, strict=True))
        experiment.stress(short, original, variants, samples, result)
        for mode in ("joined_body", "wrapped_body"):
            self.assertEqual(result["blend"][mode]["total"]["tp"], 0)
            self.assertEqual(len(result["blend"][mode]["flipped_ids"]), 45)
            self.assertEqual(result["A0"][mode + "_fixed"]["flipped_ids"], [])
        with self.assertRaisesRegex(ValueError, "Missing layout"):
            experiment.stress(short, original, variants, samples[:-1], result)

    def test_sentences_preserve_subject_and_final_request(self):
        normalize = experiment.sentence_text
        items, _ = experiment.controls(None)
        short, variants = experiment.layouts(items)
        for i, v in enumerate(variants):
            self.assertEqual(normalize(v.text), normalize(short[i // 2].text))
        for c in items:
            self.assertEqual(normalize(c.text).splitlines()[-1], c.text.splitlines()[-1])
        self.assertEqual(normalize("Title\nIntro. Intro. Tail\nrequest? Yes!"),
                         "Title\nIntro.\nTail request?\nYes!")
        with self.assertRaises(ValueError):
            normalize("subject only")

    def test_explicit_method_order_and_held_out_calibration(self):
        items, paired = experiment.controls(None)
        methods = ("ascending", "descending")
        rows = [[3, float(c.positive), -float(c.positive)] for c in items]
        result = experiment.dev.compare(items, rows, paired, methods)
        self.assertEqual(set(result), set(methods))
        self.assertEqual(result["ascending"]["short"]["total"]["tp"], 45)
        self.assertEqual(result["descending"]["short"]["total"]["unknown"], 90)
        self.assertEqual(result["descending"]["long"]["total"]["operational_misses"], 45)
        with self.assertRaisesRegex(ValueError, "Invalid score"):
            experiment.dev.checked(b"[[3,0]]", items[:1], methods)
