"""CPU rehearsal only. No labels, no arbitrary data, no classification estimates."""
import argparse
import hashlib
import html
import json
import math
from pathlib import Path
import re
import statistics
import tempfile
from minilm_box import ROOT, measure, profile, stage

def cases(dataset):
    expected=json.loads((ROOT/"rehearsal-manifest.json").read_bytes())["sha256"]["test.jsonl"]
    raw=(dataset/"test.jsonl").read_bytes()
    if hashlib.sha256(raw).hexdigest()!=expected:
        raise ValueError("Only the synthetic rehearsal corpus is permitted")
    rows=[json.loads(line) for line in raw.splitlines()]
    if len(rows)!=1000 or len({r["id"] for r in rows})!=1000:
        raise ValueError("Wrong cases")
    messages=[]
    for row in rows:
        body=row["body"]
        if row["format"]=="html":
            body=html.unescape(re.sub(r"<[^>]*>"," ",body))
        messages.append(row["subject"]+"\n"+body)
    return messages,expected

def summary(result):
    rows=result["rows"]
    values=sorted(r[2] for r in rows)
    return dict(count=len(rows),chunks=sum(r[0] for r in rows),
                median_ms=statistics.median(values),p95_ms=values[math.ceil(.95*len(rows))-1],
                p99_ms=values[math.ceil(.99*len(rows))-1],
                cpu_ms_per_case=result["cpu_ms"]/len(rows),
                per_minute=60000*len(rows)/result["wall_ms"],
                **{k:v for k,v in result.items() if k!="rows"})

def rehearse(args):
    inputs,digest=cases(args.dataset)
    args.output.mkdir(parents=True,exist_ok=False)
    with profile() as (sid,identity), tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        sizes=stage(root,args.archives,args.models,identity,args.variant)
        with (args.output/"summary.jsonl").open("x",encoding="utf-8") as out:
            for repeat in range(args.repeat):
                result=measure(root,sid,args.variant,inputs)
                report=dict(variant=args.variant,repeat=repeat,sha256=digest,**sizes,**summary(result))
                with (args.output/f"timing-{repeat}.csv").open("x",encoding="ascii") as csv:
                    csv.write("index,chunks,ms\n")
                    for i,(chunks,_,ms) in enumerate(result["rows"]):
                        csv.write(f"{i},{chunks},{ms}\n")
                print(json.dumps(report),file=out,flush=True)
                print(json.dumps(report),flush=True)

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    for arg in ("archives","models","dataset","output"):
        parser.add_argument(arg,type=Path)
    parser.add_argument("--variant",choices=["int8","fp32"],default="int8")
    parser.add_argument("--repeat",type=int,choices=range(1,6),default=5)
    rehearse(parser.parse_args())
