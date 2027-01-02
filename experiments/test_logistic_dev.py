import json
import unittest

import logistic_dev as dev
import logistic_worker as worker

try:
    import numpy as np
except ImportError:
    np = None


class LogisticTest(unittest.TestCase):
    def test_training_partition(self):
        languages = worker.partitions()
        self.assertEqual(len(languages), 345)
        self.assertEqual([languages.count(lang) for lang in ("cs", "en", "sk")], [165, 90, 90])
        self.assertEqual(languages[-45:], ["cs", "en", "sk"]*15)
        self.assertEqual(len(worker.ROBUST), len(worker.METHODS))

    def test_nested_curves_keep_contexts_and_translations_together(self):
        for seed in worker.SEEDS:
            small, large = (worker.subsets(n, seed) for n in (5, 10))
            self.assertEqual((sum(small), sum(large)), (115, 230))
            self.assertTrue(all(not a or b for a, b in zip(small, large, strict=True)))
            for mask in (small, large):
                for start, stop, width in ((0, 300, 20), (300, 345, 3)):
                    for i in range(start, stop, width):
                        self.assertEqual(len(set(mask[i:i+width])), 1)
        self.assertEqual(len(worker.CURVE), len(worker.METHODS))

    def test_stable_sentence_input_preserves_last_request(self):
        items = dev.dev.cases()
        short, variants = dev.action.layouts(items)
        for i, item in enumerate(variants):
            self.assertEqual(dev.sentences(item.text), dev.sentences(short[i//2].text))
        for item in items:
            self.assertTrue(dev.sentences(item.text).endswith(item.text.splitlines()[-1]))
        self.assertEqual(dev.sentences("Title\nTitle\nFirst. Last\nline."),
                         "Title\nFirst.\nLast line.")
        self.assertEqual(dev.sentences("Title\nTitle"), "Title\nTitle")
        self.assertEqual(dev.sentences("Title\nFirst. First."), "Title\nFirst.\nFirst.")

    def test_snapshot_cannot_change_inputs_methods_or_layout(self):
        import tempfile
        from pathlib import Path
        items = dev.dev.cases()[:3]
        rows = [[3]+[-0.000001]*len(worker.METHODS) for _ in items]
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)/"scores.json"
            path.write_text(dev.snapshot(items, worker.METHODS, False, rows, [1]), encoding="ascii")
            self.assertEqual(dev.replay(path, items, worker.METHODS, False), (rows, [1]))
            for cases, methods, mode in [(items[::-1], worker.METHODS, False),
                                         (items, worker.CURVE, False), (items, worker.METHODS, True)]:
                with self.assertRaises(ValueError):
                    dev.replay(path, cases, methods, mode)

    def test_validated_worker_frame(self):
        item = dev.dev.cases()[0]
        row = [3]+[0]*len(worker.METHODS)
        for ids in ([0, 0], [345], [False], [2, 1], [-1], "invalid"):
            with self.assertRaises(ValueError):
                dev.checked(json.dumps(dict(rows=[row], hard=ids)).encode(), [item])
        self.assertEqual(dev.checked(json.dumps(dict(rows=[row], hard=[0,344])).encode(),
                                     [item]), ([row], [0,344]))
        with self.assertRaises(ValueError):
            dev.checked(b"x"*65537, [item])

    def test_thresholds_are_never_refit_on_alternate_layouts_or_pilot(self):
        items = dev.dev.cases()
        short, variants = dev.action.layouts(items)
        pilot = [dev.dev.Case("pilot", "en", False, False, "Synthetic")]
        base = [[3]+[float(c.positive)]*len(worker.ROBUST) for c in items]
        changed = [[3]+[0.]*len(worker.ROBUST) for _ in variants]
        rows = base + [[3]+[1.]*len(worker.ROBUST)] + changed
        result = dev.summarize(items+pilot, set(items), short, variants, rows, worker.ROBUST)
        for method in result.values():
            self.assertEqual(method["short"]["total"]["tp"], 45)
            self.assertEqual(method["short_to_pilot"]["total"]["fp"], 1)
            for layout in ("joined", "wrapped"):
                self.assertEqual(method[layout]["thresholds"], method["short"]["thresholds"])
                self.assertEqual(method[layout]["total"]["tp"], 0)
        with self.assertRaises(ValueError):
            dev.summarize(items+pilot, set(items), short, variants, rows[:-1])

    @unittest.skipIf(np is None, "NumPy is installed in the offline experiment environment")
    def test_miners_exclude_whole_training_groups(self):
        from unittest.mock import patch
        pos = np.ones((345, 3))
        neg = -pos
        masks = []

        def intercept(x, y, mask):
            masks.append(mask)
            return np.ones(3), 0.

        with patch.object(worker, "fit", intercept):
            self.assertFalse(worker.hard_examples(pos, neg).any())
        self.assertTrue((np.stack(masks).sum(axis=0) == 4).all())
        for mask in masks:
            for group in (mask[:300].reshape(15, 20), mask[300:].reshape(15, 3)):
                self.assertTrue((group == group[:, :1]).all())

    @unittest.skipIf(np is None, "NumPy is installed in the offline experiment environment")
    def test_fit_and_adaptation_do_not_mutate_source_model(self):
        pos = np.array([[1., 0.], [1., 0.], [0., 1.]])
        en = np.array([True, True, False])
        w, b = worker.fit(pos, -pos, en)
        self.assertGreater(w[0], 0.)
        self.assertEqual(w[1], 0.)
        other, _ = worker.fit(pos, -pos, ~en, initial=(w, b))
        self.assertGreater(other[1], 0.)
        self.assertEqual(w[1], 0.)
