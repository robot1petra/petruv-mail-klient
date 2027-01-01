import unittest
from evaluate import summary,threshold,evaluate,MODES
def p(risk="Low",status="complete"):
    return {"risk":risk,"status":status,"truncated":False}

class Metrics(unittest.TestCase):
    def test_unknown_counts_as_operational_miss(self):
        r=summary([(True,p("Critical")),(True,p("Unknown","timeout")),(False,p("Medium")),(False,p("High"))])
        self.assertEqual(r["matrix_actual_by_predicted"],[[1,1],[1,1]])
        self.assertEqual((r["timeout"],r["unknown_positive"]),(1,1))
        self.assertEqual(r["coverage"]["value"],.75)
        self.assertEqual(r["recall"]["value"],.5)
        self.assertAlmostEqual(r["recall"]["wilson95"][0],.0945312,6)
        self.assertEqual(r["simulated_per_10000"][0]["correct_alerts"],5)
        self.assertEqual(r["f1"],.5)
    def test_zero(self):
        self.assertIsNone(summary([])["accuracy"])
        self.assertIsNone(summary([(False,p())])["precision"])
        self.assertIsNone(summary([(False,p("Unknown","crash"))])["accuracy_covered"])
        with self.assertRaises(ValueError):
            summary([(True,p("Low","invalid"))])
    def test_development_only(self):
        truth={0:True,1:True,2:False}
        scores={0:1,1:None,2:0}
        self.assertEqual(threshold(truth,scores,partition="dev")["recall"],.5)
        with self.assertRaises(ValueError):
            threshold(truth,scores,partition="test")
        self.assertIsNone(threshold(truth,{0:1,1:1,2:1},partition="dev"))
    def test_five_aligned_modes(self):
        labels={"id":{"language":"cs","class":"no_link","categories":["secrecy"]}}
        runs={k:{"id":p()} for k in MODES}
        runs["A"]["id"]=p("High")
        result=evaluate(labels,runs)
        self.assertEqual(result["different_alerts"],["id"])
        self.assertEqual(result["A"]["tag/secrecy"]["tp"],1)
        del runs["B"]["id"]
        with self.assertRaises(ValueError):
            evaluate(labels,runs)
if __name__=="__main__":
    unittest.main()
