import io
import json
import struct
import sys
import unittest
from pathlib import Path
from unittest.mock import patch, Mock

if sys.platform == "win32":
    import reader_a0 as reader


def frame(data):
    return struct.pack("<I", len(data)) + data


def reply(values):
    return json.dumps(dict(rows=[values], prepare_ms=0, vector_bytes=921600)).encode()


@unittest.skipUnless(sys.platform == "win32", "Windows supervisor")
class ReaderTests(unittest.TestCase):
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
