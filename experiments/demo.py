"""Recompute the fixed MiniLM showcase. No external messages or mailbox input."""
import argparse
import json
import math
from pathlib import Path
import subprocess
import tempfile
from appcontainer import profile,run
from bank import TAGS,bank
from minilm_box import ROOT,stage,unique

def checked(raw):
    if not 0<len(raw)<=65536:
        raise ValueError("Invalid response size")
    result=json.loads(raw.decode("ascii"),object_pairs_hook=unique)
    if type(result)!=dict or set(result)!={"prepare_ms","vector_bytes","rows"}:
        raise ValueError("Unexpected response")
    if (type(result["prepare_ms"]) not in (int,float) or not 0<=result["prepare_ms"]<=120000
        or type(result["vector_bytes"])!=int or result["vector_bytes"]!=600*384*4):
        raise ValueError("Unexpected reference metrics")
    rows=result["rows"]
    if type(rows)!=list or len(rows)!=6:
        raise ValueError("Wrong result count")
    for row in rows:
        if (type(row)!=list or len(row)!=len(TAGS) or
            any(type(n) not in (int,float) or not -2<=n<=2 or not math.isfinite(n) for n in row)):
            raise ValueError("Invalid score")
    return json.dumps(rows,allow_nan=False,separators=(",",":")).encode("ascii")

def compute(archives,models):
    bank()
    cases=json.loads((ROOT/"examples.json").read_bytes())
    if not isinstance(cases,list) or len(cases)!=6 or any(type(s)!=str or not 1<=len(s)<=500 for s in cases):
        raise ValueError("Unexpected controls")
    with profile() as (sid,identity), tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        stage(root,archives,models,identity,"int8")
        raw,_=run(root/"python.exe",["-I","-B","minilm_worker.py","int8","bank-v1"],sid,
                  payload=json.dumps(cases,ensure_ascii=False).encode("utf-8"))
        return checked(raw)

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("archives",type=Path)
    parser.add_argument("models",type=Path)
    mode=parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--exe",type=Path)
    mode.add_argument("--export",type=Path)
    parser.add_argument("--lang",choices=("cs","en"),default="cs")
    args=parser.parse_args()
    scores=compute(args.archives,args.models)
    if args.export:
        with args.export.open("xb") as file:
            file.write(scores+b"\n")
    else:
        subprocess.run([str(args.exe.resolve(strict=True)),"--minilm-pipe","--lang",args.lang],
                       input=scores,check=True)
