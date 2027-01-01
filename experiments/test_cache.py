from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import tempfile
import subprocess
import sys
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

    def test_reservation_visible_to_second_connection(self):
        with tempfile.TemporaryDirectory() as root:
            path=Path(root)/"test.sqlite"
            owner=Cache(path)
            reader=Cache(path)
            calls=[]
            result=dict(risk="Medium",status="complete",truncated=False)
            def unexpected():
                calls.append("reader")
                return result
            def analyze():
                calls.append("owner")
                self.assertEqual(reader.decide("a","i","B","v2",unexpected),failed())
                return result
            try:
                self.assertEqual(owner.decide("a","i","B","v1",analyze),result)
                self.assertEqual(reader.decide("a","i","B","v2",unexpected),result)
                self.assertEqual(calls,["owner"])
                reader.forget("a")
                for table in ("sessions","verdict"):
                    self.assertEqual(owner.db.execute("SELECT COUNT(*) FROM "+table).fetchone()[0],0)
            finally:
                owner.close()
                reader.close()

    def test_disconnect_from_another_process(self):
        with tempfile.TemporaryDirectory() as root:
            path=Path(root)/"test.sqlite"
            cache=Cache(path)
            calls=[]
            def run():
                subprocess.run([sys.executable,"-B","-c",
                    "from cache import Cache; import sys; c=Cache(sys.argv[1]); "
                    "c.forget('a'); c.close()",str(path)],
                    cwd=Path(__file__).resolve().parent,check=True,timeout=15)
                calls.append(1)
                return dict(risk="Low",status="complete",truncated=False)
            try:
                self.assertEqual(cache.decide("a","i","A","v",run),failed())
                self.assertEqual(calls,[1])
                self.assertEqual(cache.db.execute("SELECT COUNT(*) FROM verdict").fetchone()[0],0)
            finally:
                cache.close()

    def test_disconnect_during_inference(self):
        with tempfile.TemporaryDirectory() as root:
            path=Path(root)/"test.sqlite"
            old=Cache(path)
            fresh=Cache(path)
            current=dict(risk="High",status="complete",truncated=False)
            def switch_session():
                disconnect=Cache(path)
                try:
                    disconnect.forget("a")
                finally:
                    disconnect.close()
                self.assertEqual(fresh.decide("a","i","A","v",lambda:current),current)
                return dict(risk="Low",status="complete",truncated=False)
            try:
                stale=old.decide("a","i","A","v",switch_session)
                self.assertEqual(fresh.decide("a","i","A","v",failed),current)
                self.assertEqual(stale,failed())
                self.assertEqual(old.decide("a","new","A","v",lambda:current),failed())
                self.assertEqual(fresh.db.execute("SELECT COUNT(*) FROM verdict").fetchone()[0],1)
            finally:
                old.close()
                fresh.close()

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
