"""Rehearse scoring on a pinned synthetic dataset, with no inference."""
import argparse
import json
from pathlib import Path
from corpus import digest, encode
from evaluate import evaluate, MODES

def unique(items):
    if len(dict(items))!=len(items):
        raise ValueError("Duplicate field")
    return dict(items)

def index(data):
    result={}
    for line in data.splitlines():
        obj=json.loads(line,object_pairs_hook=unique)
        key=obj.pop("id")
        if key in result:
            raise ValueError("Duplicate ID")
        result[key]=obj
    return result

def report(dataset, predictions):
    pinned=json.loads(Path(__file__).with_name("rehearsal-manifest.json").read_bytes())
    for name in ("test.jsonl","test-labels.jsonl"):
        data=(dataset/name).read_bytes()
        if digest(data)!=pinned["sha256"][name]:
            raise ValueError("Rehearsal dataset mismatch")
    labels=index(data)
    runs={}
    hashes={}
    for mode in MODES:
        raw=(predictions/(mode+".jsonl")).read_bytes()
        hashes[mode]=digest(raw)
        runs[mode]=index(raw)
    return dict(rehearsal_only=True,dataset=pinned,prediction_sha256=hashes,results=evaluate(labels,runs))

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("dataset",type=Path)
    parser.add_argument("predictions",type=Path)
    parser.add_argument("output",type=Path)
    args=parser.parse_args()
    payload=encode(report(args.dataset,args.predictions))
    with args.output.open("xb") as out:
        out.write(payload)
