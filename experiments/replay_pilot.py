"""Reproduce the two development diagnostics without further inference."""
import argparse
import json
from pathlib import Path
from bank import PIN
from calibrate import dataset
from category_limits import classify
from corpus import digest,encode
from minilm_box import unique

def replay(folder,labels,variant):
    report=json.loads((folder/"report.json").read_bytes(),object_pairs_hook=unique)
    data=(folder/"scores.jsonl").read_bytes()
    if (report["variant"]!=variant or report["partition"]!="dev" or
        report["rehearsal_only"] is not True or report["reference_sha256"]!=PIN or
        report["scores_sha256"]!=digest(data)):
        raise ValueError("Wrong pilot")
    rows={}
    for line in data.splitlines():
        item=json.loads(line,object_pairs_hook=unique)
        if set(item)!={"id","margins"} or item["id"] in rows:
            raise ValueError("Invalid prediction")
        rows[item["id"]]=item["margins"]
    detail=classify(labels,rows)
    def counts(row):
        return {key:row[key] for key in ("tp","tn","fp","fn","tp_with_matching_category","goal_met")}
    out=dict(scores_sha256=digest(data),single=counts(detail["global_fit"]),
             categories=counts(detail["fitted"]))
    for field in ("family","language"):
        results=detail["held_out_"+field]
        out[field]=dict(single=counts(results["global_result"]),categories=counts(results["all"]),
                        no_global_threshold=results["no_global_threshold"])
    return out

if __name__=="__main__":
    p=argparse.ArgumentParser()
    for name in ("dataset","int8","fp32","output"):
        p.add_argument(name,type=Path)
    args=p.parse_args()
    _,labels=dataset(args.dataset)
    out={"partition":"dev","rehearsal_only":True,"reference_sha256":PIN}
    for variant in ("int8","fp32"):
        out[variant]=replay(getattr(args,variant),labels,variant)
    with args.output.open("xb") as f:
        f.write((json.dumps(out,indent=2,sort_keys=True)+"\n").encode())
