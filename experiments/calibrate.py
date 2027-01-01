"""Development only. Never read test scores or choose a threshold on test cases."""
import argparse
import html
import json
import math
from pathlib import Path
import re
import tempfile
from appcontainer import profile,run
from bank import TAGS,PIN,bank
from corpus import digest,encode,POSITIVE
from evaluate import threshold,summary
from category_limits import classify
from minilm_box import ROOT,stage,unique

def dataset(folder):
    pins=json.loads((ROOT/"rehearsal-manifest.json").read_bytes())["sha256"]
    def read(name):
        data=(folder/name).read_bytes()
        if digest(data)!=pins[name]:
            raise ValueError("Unrecognized rehearsal input")
        return [json.loads(line) for line in data.splitlines()]
    plain=read("dev.jsonl")
    labels={r["id"]:r for r in read("dev-labels.jsonl")}
    texts={}
    for row in plain:
        body=row["body"]
        if row["format"]=="html":
            body=html.unescape(re.sub(r"<[^>]*>"," ",body))
        texts[row["id"]]=row["subject"]+"\n"+body
    if len(texts)!=210 or set(texts)!=set(labels):
        raise ValueError("Alignment failure")
    return texts,labels

def response(raw,ids):
    if not raw or len(raw)>65536:
        raise ValueError("Frame size")
    parsed=json.loads(raw.decode("ascii"),object_pairs_hook=unique)
    if type(parsed)!=dict or set(parsed)!={"rows","prepare_ms","vector_bytes"}:
        raise ValueError("Frame schema")
    rows=parsed["rows"]
    if (type(rows)!=list or len(rows)!=len(ids) or type(parsed["vector_bytes"])!=int or
        parsed["vector_bytes"]!=600*384*4 or type(parsed["prepare_ms"]) not in (int,float)
        or not 0<=parsed["prepare_ms"]<=120000):
        raise ValueError("Frame metadata")
    scores={}
    for key,row in zip(ids,rows,strict=True):
        if (type(row)!=list or len(row)!=len(TAGS) or
            any(type(n) not in (int,float) or not -2<=n<=2 or not math.isfinite(n) for n in row)):
            raise ValueError("Invalid category scores")
        scores[key]=dict(zip(TAGS,row,strict=True))
    return scores,parsed["prepare_ms"],parsed["vector_bytes"]

def fit(labels,scores):
    truth={k:r["class"] in POSITIVE for k,r in labels.items()}
    maxima={k:max(row.values()) for k,row in scores.items()}
    selected=threshold(truth,maxima,partition="dev")
    if selected is None:
        return dict(selected=None)
    def prediction(k):
        return dict(status="complete",risk="High" if maxima[k]>=selected["threshold"] else "Low",truncated=False)
    groups={}
    for k,label in labels.items():
        for group in ["all",label["language"],label["class"]]:
            groups.setdefault(group,[]).append((truth[k],prediction(k)))
    return dict(selected=selected,stats={k:summary(v) for k,v in groups.items()},
                families=len({v["family"] for v in labels.values()}))

def pilot(archives,models,folder,output,variant):
    bank()
    texts,labels=dataset(folder)
    controls=["Výuková ukázka cizího přístupu. "*80+"\n"+bank()["mfa"][0][0],
              "Community planning meeting. "*80+"\n"+bank()["pressure"][0][10]]
    payload=json.dumps([*texts.values(),*controls],ensure_ascii=False).encode()
    stats={}
    with profile() as (sid,identity), tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        stage(root,archives,models,identity,variant)
        raw,_=run(root/"python.exe",["-I","-B","minilm_worker.py",variant,"bank-v1"],
                  sid,payload=payload,stats=stats)
    scores,ms,size=response(raw,[*texts,"control_cs","control_en"])
    for key,tag in (("control_cs","mfa"),("control_en","pressure")):
        if scores.pop(key)[tag]<=0:
            raise ValueError("Last segment check failed")
    result=fit(labels,scores)
    result["categories"]=classify(labels,scores)
    output.mkdir(parents=True,exist_ok=False)
    records=b"".join(encode({"id":key,"margins":values}) for key,values in scores.items())
    report=dict(partition="dev",rehearsal_only=True,variant=variant,reference_sha256=PIN,
                scores_sha256=digest(records),prepare_ms=ms,vector_bytes=size,**stats,**result)
    (output/"scores.jsonl").write_bytes(records)
    (output/"report.json").write_bytes(encode(report))
    print(json.dumps({k:v for k,v in report.items() if k not in ("stats","categories")}))

if __name__=="__main__":
    p=argparse.ArgumentParser()
    for name in ("archives","models","dataset","output"):
        p.add_argument(name,type=Path)
    p.add_argument("--variant",choices=["int8","fp32"],default="int8")
    args=p.parse_args()
    pilot(args.archives,args.models,args.dataset,args.output,args.variant)
