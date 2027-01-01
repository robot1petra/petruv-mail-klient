"""Replay five development modes from independent pilot outputs. No model calls."""
import argparse
import html
import json
import math
from pathlib import Path
import re
from corpus import POSITIVE,digest,encode
from evaluate import evaluate,hit,threshold,validate_prediction
from technical_pilot import pinned

def unique(items):
    if len(dict(items))!=len(items):
        raise ValueError("Duplicate key")
    return dict(items)

def parse(raw):
    return json.loads(raw,object_pairs_hook=unique)

def prediction(risk,truncated=False,status=None):
    item=dict(risk=risk,truncated=truncated,status=status or ("unknown" if risk=="Unknown" else "complete"))
    validate_prediction(item)
    return item

def combine(rule,model):
    # A missing model must stay visible unless an independent rule already fires.
    if rule["risk"]=="Critical" or (hit(rule) and model["risk"]!="Critical"):
        pick=rule
    elif rule["risk"]=="Medium" and model["risk"]=="Low":
        pick=rule
    else:
        pick=model
    return dict(pick,truncated=rule["truncated"] or model["truncated"])

def read_a(folder,labels):
    raw=(folder/"scores.jsonl").read_bytes()
    report=parse((folder/"report.json").read_bytes())
    if (digest(raw)!=report["scores_sha256"] or report["partition"]!="dev" or
        report["variant"]!="int8" or report["rehearsal_only"] is not True):
        raise ValueError("Wrong A report")
    scores={}
    for line in raw.splitlines():
        row=parse(line)
        key=row["id"]
        vals=row["margins"]
        if (key in scores or type(vals)!=dict or len(vals)!=15 or
                not all(type(v) in (float,int) and -2<=v<=2 for v in vals.values())):
            raise ValueError("Invalid A scores")
        scores[key]=max(vals.values())
    if set(scores)!=set(labels):
        raise ValueError("Unaligned A")
    # Keep whole template families out of fitting. Model B uses a fixed prompt and High cutoff.
    decisions={}
    cuts={}
    for group in sorted({v["family"] for v in labels.values()}):
        train={k:v["class"] in POSITIVE for k,v in labels.items() if v["family"]!=group}
        point=threshold(train,{k:scores[k] for k in train},partition="dev")
        if point is None:
            raise ValueError("No usable development cutoff")
        cuts[group]=point["threshold"]
        for k in set(labels)-set(train):
            decisions[k]=prediction("High" if scores[k]>=cuts[group] else "Low")
    return decisions,cuts

def read_b(folder,texts):
    if (folder/"inputs.sha256").read_text(encoding="ascii")!=digest(encode(texts)):
        raise ValueError("Different text projection")
    expected={f"batch-{n}.json" for n in range(0,len(texts),42)}
    if {p.name for p in folder.glob("batch-*.json")}!=expected:
        raise ValueError("Incomplete or unexpected batches")
    predictions={}
    stats=[]
    durations=[]
    for n in range(0,len(texts),42):
        obj=parse((folder/f"batch-{n}.json").read_bytes())
        batch=obj["results"]
        if set(batch)!=set(list(texts)[n:n+42]):
            raise ValueError("Batch membership mismatch")
        stats.append(obj["stats"])
        for k,row in batch.items():
            predictions[k]=prediction(row["risk"],row["truncated"],row["status"])
            times=[row[f] for f in ("input_ms","generation_ms")]
            if times==[None,None] and row["status"] in {"timeout","error"}:
                continue
            if any(type(t)!=int or not 0<=t<=690000 for t in times):
                raise ValueError("Invalid timing")
            durations.append(sum(times))
    ordered=sorted(durations)
    return predictions,dict(worker_stats=stats,timed_cases=len(ordered),
                            **{f"p{q}_ms":ordered[math.ceil(q*len(ordered)/100)-1] if ordered else None
                               for q in (50,95,99)})

def compare(dataset,technical,a,b):
    inputs={}
    for line in pinned(dataset,"dev.jsonl").splitlines():
        item=parse(line)
        body=item["body"]
        if item["format"]=="html":
            body=html.unescape(re.sub(r"<[^>]*>"," ",body))
        inputs[item["id"]]=item["subject"]+"\n"+body
    labels={r["id"]:r for r in map(parse,pinned(dataset,"dev-labels.jsonl").splitlines())}
    tech=parse(technical.read_bytes())
    if set(tech)!=set(inputs) or set(inputs)!=set(labels) or len(inputs)!=210:
        raise ValueError("Membership mismatch")
    rules={k:prediction(r["risk"],r["truncated"]) for k,r in tech.items()}
    mini,cuts=read_a(a,labels)
    qwen,times=read_b(b,inputs)
    modes={"rules":rules,"A":mini,"B":qwen}
    for model in ("A","B"):
        modes["rules+"+model]={k:combine(rules[k],modes[model][k]) for k in labels}
    return dict(partition="dev",rehearsal_only=True,text_sha256=digest(encode(inputs)),
                family_limits=cuts,qwen_timings=times,results=evaluate(labels,modes))

if __name__=="__main__":
    p=argparse.ArgumentParser()
    for arg in ("dataset","technical","a","b","output"):
        p.add_argument(arg,type=Path)
    args=p.parse_args()
    data=compare(args.dataset,args.technical,args.a,args.b)
    with args.output.open("xb") as file:
        file.write(encode(data))
