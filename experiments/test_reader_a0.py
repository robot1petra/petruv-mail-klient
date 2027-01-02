import io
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


def reply(values):
    return json.dumps(dict(rows=[values], prepare_ms=0, vector_bytes=921600)).encode()


@unittest.skipUnless(sys.platform == "win32", "Windows supervisor")
class ReaderTests(unittest.TestCase):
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
        self.assertEqual(client.stdin.getvalue(), b"PM-A0-v1\n"+frame(b"[]")+frame(b"["+b"0,"*14+b"0]"))

    def test_truncated_request_cancels_waiting_worker(self):
        frames = []
        def worker(*args, pending, **kwargs):
            frames.append(pending.result(timeout=5))

        client = Mock(stdout=io.BytesIO(frame(b"test")[:-1]), stdin=io.BytesIO())
        with patch.object(reader, "prepare"), patch.object(reader, "run", worker):
            with self.assertRaises(ValueError):
                reader.serve(client, Path("."), None)
        self.assertEqual(frames, [None])
