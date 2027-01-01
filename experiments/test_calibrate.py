from pathlib import Path
import tempfile
import unittest
from bank import TAGS,bank
from calibrate import dataset,response
from category_limits import classify,hits,select
from corpus import canonical,encode,freeze
from synthetic import generate

def uniform(n):
    return dict.fromkeys(TAGS,n)

class Calibration(unittest.TestCase):
    def test_reference_separation(self):
        rows=bank()
        self.assertEqual(len(rows),15)
        all_text={canonical(t) for pair in rows.values() for group in pair for t in group}
        self.assertEqual(len(all_text),600)
        splits=generate()
        for split in splits.values():
            for record in split:
                body=canonical(record["input"]["body"])
                self.assertFalse(any(t in body for t in all_text))

    def test_development_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/"fixtures"
            freeze(generate(),root)
            (root/"test.jsonl").unlink()
            (root/"test-labels.jsonl").unlink()
            texts,labels=dataset(root)
            self.assertEqual(len(texts),210)
            self.assertEqual(set(labels),set(texts))
            (root/"dev.jsonl").write_bytes(b"edited")
            with self.assertRaises(ValueError):
                dataset(root)

    def test_bank_output(self):
        valid=dict(prepare_ms=10,vector_bytes=921600,rows=[[.03]*15])
        self.assertEqual(response(encode(valid),["a"])[0]["a"]["pressure"],.03)
        for changes in [dict(rows=[]),dict(rows=[[0]*14]),dict(rows=[[float("nan")]*15]),
                        dict(rows=[[True]*15]),dict(extra=1),dict(vector_bytes=0),dict(prepare_ms=-1)]:
            with self.assertRaises(ValueError):
                response(encode(valid|changes),["a"])

    def test_budget_is_joint_and_ties_do_not_trigger(self):
        truth={str(i):False for i in range(100)}|{"x":True,"y":True}
        scores={k:uniform(0) for k in truth}
        scores["0"]["payment"]=scores["1"]["support"]=1
        scores["x"]["payment"]=scores["y"]["support"]=.5
        with self.assertRaises(ValueError):
            select(truth,scores,partition="test")
        limits=select(truth,scores,partition="dev")
        alerts={k for k,row in scores.items() if hits(row,limits)}
        self.assertEqual(sum(truth[k] for k in alerts),1)
        self.assertEqual(len(alerts),2)
        del truth["99"],scores["99"]
        limits=select(truth,scores,partition="dev")
        self.assertFalse(any(hits(row,limits) for row in scores.values()))

    def test_held_out_examples_do_not_set_their_own_cutoffs(self):
        labels={str(i):dict(language=["cs","en"][i%2],family=str(i),
                    categories=["fear"],**{"class":"classic" if i>=2 else "ordinary"}) for i in range(4)}
        scores={str(i):uniform(i) for i in range(3)}|{"3":uniform(2)}
        result=classify(labels,scores)
        self.assertEqual(result["fitted"]["fp"],0)
        self.assertEqual(result["held_out_family"]["all"]["fp"],1)
        self.assertEqual(result["held_out_language"]["all"]["fp"],1)
        self.assertFalse(result["held_out_family"]["all"]["goal_met"])
