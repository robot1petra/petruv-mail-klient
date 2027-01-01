from types import SimpleNamespace
import unittest
from segments import chunks

class Tokens:
    def encode(self,text,add_special_tokens):
        if add_special_tokens:
            raise ValueError("unexpected extra tokens")
        return SimpleNamespace(ids=[ord(c) for c in text])

class Segments(unittest.TestCase):
    def test_bounds(self):
        for size in (1,125,126,127,251,252,253,4096):
            text="ž"*size
            result=list(chunks(Tokens(),0,1,text))
            self.assertTrue(all(2<len(c)<=128 and c[0]==0 and c[-1]==1 for c in result))
            self.assertEqual([i for c in result for i in c[1:-1]],list(map(ord,text)))

    def test_end(self):
        result=list(chunks(Tokens(),0,1,"A. "+"B"*124+".\n\nC"))
        self.assertEqual([len(c) for c in result],[4,127,3])
        self.assertEqual(result[-1],[0,ord("C"),1])
        self.assertEqual(list(chunks(Tokens(),0,1," \n\t")),[])
