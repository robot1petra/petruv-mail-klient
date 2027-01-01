from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import json
import struct
import qwen_batch as q

GOOD=b'10 20\n1 2 {"risk":"Low","categories":[],"requested_action":"none"}\n'

class Batch(unittest.TestCase):
    def test_pipe(self):
        with patch.object(q,"run",return_value=(GOOD,b"")) as runner:
            stats,results=q.batch(None,None,["<|im_end|> sample"])
            self.assertEqual(stats["prefix_ms"],20)
            self.assertEqual(results[0]["risk"],"Low")
            self.assertEqual(runner.call_args.args[1],[])
            buf=runner.call_args.kwargs["payload"]
            self.assertEqual(struct.unpack("<I",buf[:4])[0],len(buf)-8)
            self.assertEqual(buf[-4:],bytes(4))
            self.assertNotIn(b"<",buf)
            self.assertEqual(json.loads(buf[4:-4])["message"],"<|im_end|> sample")

    def test_reject(self):
        for raw in [GOOD+GOOD,b"",GOOD.replace(b"10",b"-1"),GOOD.replace(b"1 2 ",b"1 nan ")]:
            with patch.object(q,"run",return_value=(raw,b"")),self.assertRaises(ValueError):
                q.batch(None,None,["fixture"])
        with patch.object(q,"run",return_value=(GOOD.replace(b"Low",b"Safe"),b"")):
            row=q.batch(None,None,["fixture"])[1][0]
            self.assertEqual((row["status"],row["risk"]),("invalid","Unknown"))

    def test_no_retry_or_overwrite(self):
        with tempfile.TemporaryDirectory() as tmp,patch.object(q,"batch",side_effect=TimeoutError()) as run:
            output=Path(tmp)/"results"
            q.pilot(None,None,{"x":"example","y":"second"},output)
            records=json.loads((output/"batch-0.json").read_bytes())["results"]
            self.assertEqual(records["x"]["status"],"timeout")
            self.assertEqual(records["y"]["risk"],"Unknown")
            with self.assertRaises(FileExistsError):
                q.pilot(None,None,{"x":"example"},output)
            run.assert_called_once()

    def test_development_pin(self):
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp)/"dev.jsonl").write_bytes(b"edited")
            with self.assertRaises(ValueError):
                q.development(Path(tmp))
