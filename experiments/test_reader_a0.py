import hashlib
import io
import tempfile
import json
import struct
import sys
import unittest
from pathlib import Path
from unittest.mock import patch, Mock

if sys.platform == "win32":
    import reader_a0 as reader
    import appcontainer


def frame(data):
    return struct.pack("<I", len(data)) + data


def reply(values, **changes):
    stats = dict(count=2, tokens=129, lengths=[126, 3])
    stats.update(changes)
    return json.dumps(dict(rows=[values], prepare_ms=0, vector_bytes=921600, segments=stats)).encode()


@unittest.skipUnless(sys.platform == "win32", "Windows supervisor")
class ReaderTests(unittest.TestCase):
    def test_recipe_matches_packaged_inputs(self):
        self.assertEqual(reader.recipe(Path(reader.__file__).parent), reader.RECIPE_SHA)

    def test_matrix_verified_before_use_and_never_granted_in_place(self):
        data = b"v" * reader.BANK_SIZE
        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(reader, "BANK_SHA", hashlib.sha256(data).hexdigest()), \
                patch.object(reader, "recipe", return_value=reader.RECIPE_SHA) as recipe, \
                patch.object(reader, "run", return_value=(data, None)) as worker:
            folder = Path(tmp)
            def stage(name):
                root = folder/name
                root.mkdir()
                return reader.prepare(root, None, folder)
            self.assertFalse(stage("initial"))
            self.assertTrue(stage("hit"))
            self.assertEqual(worker.call_count, 1)
            stored = folder/reader.BANK_NAME
            self.assertFalse(stored.samefile(folder/"hit"/"bank.f32"))
            self.assertEqual((folder/"hit"/"bank.f32").read_bytes(), data)
            recipe.return_value = "changed"
            self.assertFalse(stage("different_model"))
            self.assertEqual(worker.call_count, 2)
            recipe.return_value = reader.RECIPE_SHA
            for i, bad in enumerate((b"", data[:-1], data+b"x", b"x"+data[1:])):
                stored.write_bytes(bad)
                self.assertFalse(stage(str(i)))
                self.assertEqual(stored.read_bytes(), bad)
                self.assertEqual((folder/str(i)/"bank.f32").read_bytes(), data)
            self.assertEqual(worker.call_count, 6)

    def test_unknown_cpu_matrix_is_transient_and_readonly_folder_is_allowed(self):
        data = b"0" * reader.BANK_SIZE
        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(reader, "recipe", return_value=reader.RECIPE_SHA), \
                patch.object(reader, "run", return_value=(data, None)):
            models = Path(tmp)
            root = models/"stage"
            root.mkdir()
            self.assertFalse(reader.prepare(root, None, models))
            self.assertFalse((models/reader.BANK_NAME).exists())
            root = models/"stage2"
            root.mkdir()
            with patch.object(reader, "BANK_SHA", hashlib.sha256(data).hexdigest()), \
                    patch.object(reader.os, "rename", side_effect=PermissionError()):
                self.assertFalse(reader.prepare(root, None, models))
                self.assertEqual((root/"bank.f32").read_bytes(), data)
            self.assertEqual(set(models.iterdir()), {root, models/"stage"})

    def test_bad_worker_output_cannot_seed_model_directory(self):
        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(reader, "recipe", return_value=reader.RECIPE_SHA), \
                patch.object(reader, "run", return_value=(b"short", None)):
            root = Path(tmp)
            with self.assertRaises(ValueError):
                reader.prepare(root, None, root)
            self.assertFalse(list(root.iterdir()))

    def test_idle_process_is_signalled_before_stage_cleanup(self):
        with patch.object(appcontainer, "wait", side_effect=[258, 0]) as wait, \
                patch.object(appcontainer, "api") as api:
            appcontainer.finish_worker(11, 22)
            api.return_value.assert_called_once_with(22, 1)
            self.assertEqual([args.args for args in wait.call_args_list], [(11, 0), (11, 5000)])

    def test_finished_process_is_not_terminated_again(self):
        with patch.object(appcontainer, "wait", return_value=0), patch.object(appcontainer, "api") as api:
            appcontainer.finish_worker(11, 22)
            api.assert_not_called()

    def test_cleanup_timeout_is_not_reported_as_success(self):
        with patch.object(appcontainer, "wait", return_value=258), patch.object(appcontainer, "api"):
            with self.assertRaises(OSError):
                appcontainer.finish_worker(11, 22)

    def test_idle_worker_cleanup_failure_reaches_supervisor(self):
        def worker(*args, pending, **kwargs):
            self.assertIsNone(pending.result(timeout=5))
            raise OSError("idle worker did not stop")

        client = Mock(stdout=io.BytesIO(), stdin=io.BytesIO())
        client.wait.return_value = 0
        with patch.object(reader, "prepare"), patch.object(reader, "run", worker):
            with self.assertRaises(OSError):
                reader.serve(client, Path("."), None)

    def test_bridge_gate_rejects_missing_extra_or_unexpected_input(self):
        expected = json.dumps(["Replacement message\nLocal test"]).encode()
        for data, sent in [(b"", []), (frame(b"unexpected"), []),
                           (frame(expected)*2, [expected])]:
            seen = []
            def worker(*args, pending, **kwargs):
                value = pending.result(timeout=5)
                if value is not None:
                    seen.append(value)
                return reply([0]*15), b""

            client = Mock(stdout=io.BytesIO(data), stdin=io.BytesIO())
            client.wait.return_value = 0
            with patch.object(reader, "prepare"), patch.object(reader, "run", worker):
                with self.assertRaises(ValueError):
                    reader.serve(client, Path("."), None, check_bridge=True)
            self.assertEqual(seen, sent)

    def test_segment_counts_are_bounded_and_consistent(self):
        for invalid in [dict(count=True), dict(tokens=False), dict(lengths=[126, True]),
                        dict(count=1), dict(tokens=130), dict(lengths=[127, 2]),
                        dict(count=65, lengths=[2]*64, tokens=128),
                        dict(count=65, lengths=[2]*64, tokens=255), dict(text="unexpected")]:
            with self.assertRaises(ValueError):
                reader.result(reply([0]*15, **invalid))
        valid = dict(count=65, lengths=[126]*64, tokens=8065)
        self.assertEqual(json.loads(reader.result(reply([0]*15, **valid))),
                         dict(scores=[0]*15, segments=valid))

    def test_strict_output(self):
        for invalid in [[], [False]*15, [0]*16, [2.01]*15, [float("nan")]*15]:
            with self.assertRaises(ValueError):
                reader.result(reply(invalid))
        with self.assertRaises(ValueError):
            reader.result(b"A"*8193)

    def test_each_frame_has_its_own_job_and_idle_job_exits(self):
        frames = []
        def worker(*args, pending, **kwargs):
            payload = pending.result(timeout=5)
            frames.append(payload)
            if payload == b"first":
                raise TimeoutError()
            return reply([0]*15), b""

        client = Mock(stdout=io.BytesIO(frame(b"first")+frame(b"second")), stdin=io.BytesIO())
        client.wait.return_value = 0
        with patch.object(reader, "prepare"), patch.object(reader, "run", worker):
            self.assertEqual(reader.serve(client, Path("."), None), 0)
        self.assertEqual(frames, [b"first", b"second", None])
        self.assertEqual(client.stdin.getvalue(),
                         b"PM-A0-v2\n"+frame(b"[]")+frame(reader.result(reply([0]*15))))

    def test_truncated_request_cancels_waiting_worker(self):
        frames = []
        def worker(*args, pending, **kwargs):
            frames.append(pending.result(timeout=5))

        client = Mock(stdout=io.BytesIO(frame(b"test")[:-1]), stdin=io.BytesIO())
        with patch.object(reader, "prepare"), patch.object(reader, "run", worker):
            with self.assertRaises(ValueError):
                reader.serve(client, Path("."), None)
        self.assertEqual(frames, [None])
