from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import appcontainer
import minilm_box as box
import demo
import json

class Contract(unittest.TestCase):
    def test_validate(self):
        raw=b'{"load_ms":150,"rows":[[5,0.5,145.7]]}'
        self.assertEqual(box.checked(raw,1)["rows"][0][0],5)
        for data in [b"",raw*2,raw[:-1],raw+b" "*65536,raw.replace(b"5,",b"false,",1),
                     raw.replace(b"0.5",b"NaN"),raw.replace(b"0.5",b"3"),
                     raw.replace(b"145.7",b"-1"),raw.replace(b"150",b"true"),
                     raw[:-1]+b',"extra":1}',raw[:-1]+b',"load_ms":0}']:
            with self.assertRaises(ValueError):
                box.checked(data,1)
        with self.assertRaises(ValueError):
            box.checked(raw,2)

    def test_pipe_only(self):
        with patch.object(box,"run",return_value=(b'{"load_ms":1,"rows":[[1,0,1]]}',b"")) as run:
            box.measure(Path("."),None,"int8",["fixture-42"])
            self.assertNotIn("fixture-42",str(run.call_args.args))
            self.assertIn(b"fixture-42",run.call_args.kwargs["payload"])
        with self.assertRaises(ValueError):
            appcontainer.run(None,[],None,payload=b"x"*524289)

    def test_no_fallback(self):
        with patch.object(box,"profile",side_effect=OSError()),patch.object(box,"run") as run:
            with self.assertRaises(OSError):
                box.smoke(None,None,"int8")
            run.assert_not_called()

    def test_integrity(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            self.assertEqual(len(demo.bank()),15)
            (root/box.PYTHON).write_bytes(b"altered")
            with self.assertRaises(ValueError):
                box.stage(root,root,root,None,"int8")

    def test_showcase(self):
        reply=dict(rows=[[0]*15 for _ in range(6)],prepare_ms=10,vector_bytes=921600)
        encode=lambda obj: json.dumps(obj).encode("ascii")
        self.assertEqual(json.loads(demo.checked(encode(reply))),reply["rows"])
        for bad in [dict(rows=[]),dict(rows=[[True]*15]*6),dict(rows=[[3]*15]*6),
                    dict(rows=[[float("nan")]*15]*6),dict(rows=[[0]*16]*6),
                    dict(vector_bytes=0),dict(extra="text")]:
            with self.assertRaises(ValueError):
                demo.checked(encode({**reply,**bad}))
