"""Non-network checks. The classifier tests require the optional CPU wheel set."""
import unittest
from public_inventory import annotations, inventory
try:
    import numpy as np
except ModuleNotFoundError:
    np = None


class InventoryTests(unittest.TestCase):
    def test_hash_before_archive_parser(self):
        with self.assertRaisesRegex(ValueError, "unapproved archive"):
            inventory(b"not an archive")

    def test_by_name_not_position(self):
        a = b"a;b;c;d;e;f;g\r\n0;1;0;0;0;0;0\r\n"
        b = b"b;a;c;d;e;f;g\n1;0;0;0;0;0;0\n\n"
        self.assertEqual(annotations(a)[1], annotations(b)[1])
        self.assertNotEqual(annotations(a)[0], annotations(b)[0])
        for bad in (a.replace(b"b", b"a"), a.replace(b"1", b"2"), a + b"0;1\n"):
            with self.assertRaises(ValueError):
                annotations(bad)


@unittest.skipIf(np is None, "optional MiniLM CPU dependencies")
class FrozenTests(unittest.TestCase):
    def test_tail_and_short(self):
        from frozen_pilot import pool
        a = np.array([[1., 0.]])
        np.testing.assert_array_equal(pool(a), [1., 0., 1., 0.])
        long = np.repeat(a, 200, axis=0)
        long[-1] = [0., 1.]
        np.testing.assert_allclose(pool(long), [.995, .005, 0., 1.])
        for bad in (long[:0], np.array([[np.nan]])):
            with self.assertRaises(ValueError):
                pool(bad)

    def test_training_errors_only_and_rules_pin(self):
        from frozen_pilot import hard_examples, technical_features
        family = np.repeat(np.arange(4), 2)
        y = np.array([0, 0, 0, 0, 1, 1, 1, 1])
        a0 = np.array([.95, .2, .1, .2, .9, .8, .7, .6])
        np.testing.assert_array_equal(hard_examples(y, family, a0),
                                      [True, False, False, False, False, False, False, False])
        with self.assertRaises(ValueError):
            technical_features(b"{}", ["unknown"])

    def test_long_last_passage(self):
        from frozen_pilot import pool
        from segments import chunks

        class Tokenizer:
            def encode(self, part, add_special_tokens):
                from types import SimpleNamespace
                return SimpleNamespace(ids=[7] * len(part))

        tokens = list(chunks(Tokenizer(), 0, 2, "a" * 1300 + "\nend"))
        self.assertTrue(all(len(item) <= 128 for item in tokens))
        self.assertEqual(tokens[-1], [0, 7, 7, 7, 2])
        vectors = np.array([[len(item)] for item in tokens])
        self.assertEqual(pool(vectors)[-1], 5)

    def test_ties_and_no_usable_threshold(self):
        from frozen_pilot import cutoff, negative_cutoff
        y = np.array([0]*20 + [1])
        scores = np.array([1., 1.] + [0.]*18 + [.5])
        self.assertIsNone(cutoff(y, scores))
        self.assertGreater(negative_cutoff(y, scores), 1.)
        scores[-1] = 2.
        self.assertEqual(cutoff(y, scores), 2.)

    def test_held_out_labels_never_change_fit_or_calibration(self):
        from frozen_pilot import folds
        y = np.array([0, 1] * 5)
        family = np.repeat(np.arange(5), 2)
        x = np.eye(2)[y]
        base = y.astype(float)
        first = next(folds(x, y, family, base))
        y[:2] = 1
        second = next(folds(x, y, family, base))
        np.testing.assert_array_equal(first[2], second[2])
        self.assertEqual(first[3:], second[3:])
        self.assertGreater(first[2][1], first[2][0])


if __name__ == "__main__":
    unittest.main()
