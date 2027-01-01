from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import appcontainer
import minilm_box as box
from minilm_perf import cases,summary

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
            (root/"test.jsonl").write_bytes(b"synthetic")
            with self.assertRaises(ValueError):
                cases(root)
            (root/box.PYTHON).write_bytes(b"altered")
            with self.assertRaises(ValueError):
                box.stage(root,root,root,None,"int8")

    def test_stats(self):
        result=summary(dict(wall_ms=60000,cpu_ms=3000,rows=[[1,0,n] for n in range(1,101)]))
        self.assertEqual((result["median_ms"],result["p95_ms"],result["p99_ms"]),(50.5,95,99))
        self.assertEqual((result["cpu_ms_per_case"],result["per_minute"]),(30,100))
        self.assertNotIn("rows",result)
