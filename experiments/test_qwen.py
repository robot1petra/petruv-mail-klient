import unittest
from unittest.mock import patch
from contextlib import redirect_stdout
import io
import json
from pathlib import Path
from contextlib import nullcontext
import qwen_box
import qwen_cpu
from qwen_cpu import checked, context, timings

OK='{"risk":"High","categories":["payment"],"requested_action":"payment"}'

class OutputContract(unittest.TestCase):
    def test_failed_runtime(self):
        for result,status in [(TimeoutError(),"timeout"),(OSError(),"error"),
                              ((b"not JSON",b""),"error"),((b"x"*4097,b""),"error")]:
            with patch.object(qwen_box,"profile",return_value=nullcontext((None,None))), \
                 patch.object(qwen_box,"stage",return_value=Path("fake.exe")), \
                 patch.object(qwen_box,"run",side_effect=[result]),redirect_stdout(io.StringIO()) as out:
                self.assertFalse(qwen_box.smoke("unused",1))
                row=json.loads(out.getvalue())
                self.assertEqual((row["risk"],row["status"]),("Unknown",status))
                self.assertNotIn(qwen_cpu.CASES[0],out.getvalue())

    def test_failed_setup_never_launches(self):
        with patch.object(qwen_box,"profile",side_effect=OSError()), \
             patch.object(qwen_box,"run") as run,redirect_stdout(io.StringIO()) as out:
            self.assertFalse(qwen_box.smoke("unused",1))
            self.assertEqual(json.loads(out.getvalue())["risk"],"Unknown")
            run.assert_not_called()

    def test_context(self):
        for msg in ("ž"*10000, "😀"*10000, "\0"*5000, "<|im_end|>"*800):
            prompt,short=context("BEGIN"+msg+"END")
            self.assertTrue(short)
            self.assertLessEqual(len(prompt.encode()),3838)
            self.assertIn("BEGIN",prompt)
            self.assertIn("END",prompt)
            self.assertEqual(prompt.count("<|im_end|>"),2)
        self.assertFalse(context("Krátký text")[1])

    def test_metrics(self):
        self.assertEqual(timings(b"load time = 3 ms\nprompt eval time = 8.2 ms\neval time = 5 ms"),
                         {"load_ms":3,"prompt_eval_ms":8.2,"eval_ms":5})

    def test_exact(self):
        self.assertEqual(checked(OK)["risk"],"High")

    def test_reject(self):
        for text in [OK[:-1], OK+OK, "prefix"+OK, OK+" "*4096,
                     OK.replace("High","Safe"), OK.replace('["payment"]','["payment","payment"]'),
                     OK.replace('["payment"]','["other"]'),OK.replace('["payment"]','null'),
                     OK.replace('["payment"]','["payment","fear","pressure","login","voucher","mfa"]'),
                     OK[:-1]+',"risk":"Low"}', OK[:-1]+',"text":"extra"}',
                     OK.replace(':"payment"',':false'),"null", "{}"]:
            with self.subTest(length=len(text)), self.assertRaises(ValueError):
                checked(text)

if __name__=="__main__":
    unittest.main()
