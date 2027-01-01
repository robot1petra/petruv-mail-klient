from io import BytesIO
import json
import struct
import unittest
from qwen_client import read_request

def request(obj):
    raw=json.dumps(obj,ensure_ascii=False).encode()
    return struct.pack("<I",len(raw))+raw

class Client(unittest.TestCase):
    def test_exact_framing(self):
        frame=request(dict(subject="Čas",body="Středa\n10.00"))
        stream=BytesIO(frame*2)
        for _ in range(2):
            self.assertEqual(read_request(stream),"Čas\nStředa\n10.00")
        self.assertEqual(stream.read(),b"")

    def test_bad_frame(self):
        for raw in [b"",bytes(4),struct.pack("<I",32769),request({})[:-1],
                    request(dict(subject="Test",body="Body",extra="x")),
                    request(dict(subject=None,body="Text")),request([]),
                    request(dict(subject="Test",body=" "))]:
            with self.assertRaises(ValueError):
                read_request(BytesIO(raw))
