"""SQLite experiment for synthetic opaque IDs. No Graph or mailbox access."""
import hashlib
import sqlite3
import threading
from evaluate import validate_prediction

def key(value):
    if not isinstance(value,str) or not value:
        raise ValueError("Missing identity")
    return hashlib.sha256(value.encode()).digest()

def failed():
    return dict(risk="Unknown",status="error",truncated=False)

class Cache:
    """One cache per worker, one connection. Reserve before inference.

    A crash leaves a durable Unknown. A concurrent reader in another process
    sees Unknown until completion. Never hold a SQLite transaction across work.
    """
    def __init__(self, path=":memory:"):
        self.lock=threading.RLock()
        self.blocked=set()
        self.db=sqlite3.connect(path,check_same_thread=False)
        self.db.execute("PRAGMA secure_delete=ON")
        self.db.execute("""CREATE TABLE IF NOT EXISTS verdict(
          account BLOB NOT NULL, item BLOB NOT NULL, variant TEXT NOT NULL,
          revision BLOB NOT NULL, risk TEXT NOT NULL, status TEXT NOT NULL,
          truncated INTEGER NOT NULL, PRIMARY KEY(account,item,variant)) WITHOUT ROWID""")

    def decide(self,account,immutable_id,variant,revision,run):
        if variant not in ("A","B","rules"):
            raise ValueError("Unknown variant")
        identity=(key(account),key(immutable_id),variant)
        with self.lock:
            if identity[0] in self.blocked:
                return failed()
            with self.db:
                inserted=self.db.execute("""INSERT OR IGNORE INTO verdict
                    VALUES (?,?,?,?,'Unknown','error',0)""",(*identity,key(revision))).rowcount
                if not inserted:
                    risk,status,truncated=self.db.execute("""SELECT risk,status,truncated FROM verdict
                        WHERE account=? AND item=? AND variant=?""",identity).fetchone()
                    result=dict(risk=risk,status=status,truncated=bool(truncated))
                    validate_prediction(result)
                    return result
            try:
                result=dict(run())
                validate_prediction(result)
            except Exception:
                return failed()
            with self.db:
                self.db.execute("""UPDATE verdict SET risk=?,status=?,truncated=?
                    WHERE account=? AND item=? AND variant=?""",
                    (result["risk"],result["status"],result["truncated"],*identity))
            return result

    def forget(self,account):
        with self.lock,self.db:
            self.blocked.add(key(account))
            self.db.execute("DELETE FROM verdict WHERE account=?",(key(account),))

    def close(self):
        with self.lock:
            self.db.close()
