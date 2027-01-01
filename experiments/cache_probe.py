"""Measure synthetic cache operations separately from model and GUI costs."""
import csv
import json
import math
import platform
from pathlib import Path
import sqlite3
import sys
import tempfile
import time
from cache import Cache

def percentile(values,q):
    return sorted(values)[math.ceil(len(values)*q)-1]

def measure(path,count,writer,repeat):
    cache=Cache(path)
    calls=0
    def stub():
        nonlocal calls
        calls+=1
        return dict(risk="Low",status="complete",truncated=False)
    results=[]
    try:
        for phase in ("reserve_and_store","hit_after_restart"):
            if phase=="hit_after_restart":
                cache.close()
                cache=Cache(path)
            before=calls
            values=[]
            for n in range(count):
                start=time.perf_counter_ns()
                result=cache.decide("synthetic",str(n),"A","stub-v1",stub)
                elapsed=time.perf_counter_ns()-start
                if result["risk"]!="Low":
                    raise RuntimeError("Bad verdict")
                writer.writerow([repeat,count,phase,n,elapsed])
                values.append(elapsed/1e6)
            if calls!=count:
                raise RuntimeError("Inference count mismatch")
            results.append(dict(repeat=repeat,count=count,phase=phase,stub_calls=calls-before,
                bytes=path.stat().st_size,median_ms=percentile(values,.5),
                p95_ms=percentile(values,.95),p99_ms=percentile(values,.99)))
    finally:
        cache.close()
    return results

if __name__=="__main__":
    out=Path(sys.argv[1])
    out.mkdir(parents=True,exist_ok=False)
    rows=[]
    with (out/"cache.csv").open("x",newline="") as stream:
        writer=csv.writer(stream)
        writer.writerow(["repeat","count","phase","index","ns"])
        for n in (1000,10000):
            for i in range(5 if n==1000 else 1):
                with tempfile.TemporaryDirectory() as tmp:
                    rows.extend(measure(Path(tmp)/"synthetic.sqlite",n,writer,i))
    report=dict(scope="standalone synthetic SQLite only",sqlite=sqlite3.sqlite_version,
                os=platform.platform(),python=platform.python_version(),measurements=rows)
    (out/"cache.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
