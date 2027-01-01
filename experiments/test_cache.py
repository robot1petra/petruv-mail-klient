from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import tempfile
import time
import unittest
from cache import Cache, failed

class CacheTest(unittest.TestCase):
    def test_restart_move_disconnect(self):
        calls=[]
        def run():
            calls.append(1)
            time.sleep(.005)
            return dict(risk="Medium",status="complete",truncated=True)
        with tempfile.TemporaryDirectory() as root:
            path=Path(root)/"test.sqlite"
            c=Cache(path)
            def open_item(folder):
                return c.decide("account-marker","immutable-marker","A","v1",run)
            with ThreadPoolExecutor(8) as pool:
                results=list(pool.map(open_item,["inbox","archive"]*8))
            self.assertEqual(len(calls),1)
            self.assertTrue(all(x==results[0] for x in results))
            c.close()
            c=Cache(path)
            self.assertEqual(c.decide("account-marker","immutable-marker","A","v2",run),results[0])
            self.assertEqual(len(calls),1)
            c.decide("other","immutable-marker","A","v2",run)
            c.decide("account-marker","immutable-marker","B","v2",run)
            self.assertEqual(len(calls),3)
            c.forget("account-marker")
            c.decide("other","immutable-marker","A","v2",run)
            self.assertEqual(len(calls),3)
            self.assertEqual(open_item("archive"),failed())
            self.assertEqual(len(calls),3)
            c.close()
            c=Cache(path)
            open_item("archive")
            self.assertEqual(len(calls),4)
            self.assertEqual(c.db.execute("SELECT COUNT(*) FROM verdict").fetchone()[0],2)
            c.close()
            self.assertNotIn(b"-marker",path.read_bytes())

    def test_crash_leaves_unknown(self):
        with tempfile.TemporaryDirectory() as root:
            path=Path(root)/"test.sqlite"
            c=Cache(path)
            def interrupted():
                raise SystemExit()
            with self.assertRaises(SystemExit):
                c.decide("a","i","A","v1",interrupted)
            c.close()
            c=Cache(path)
            self.assertEqual(c.decide("a","i","A","v2",interrupted),failed())
            c.close()

    def test_ephemeral_failure(self):
        calls=[]
        def throwing():
            calls.append(1)
            raise RuntimeError("synthetic")
        for _ in range(2):
            c=Cache()
            for _ in range(3):
                self.assertEqual(c.decide("a","i","B","v",throwing),failed())
            self.assertEqual(c.decide("a","j","B","v",lambda:{"body":"rejected"}),failed())
            c.close()
        self.assertEqual(len(calls),2)
