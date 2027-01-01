"""Score immutable predictions, never call a detector or consume message text."""
from collections import Counter
import math
from corpus import POSITIVE, SIZES, LANG

VALID={"Unknown","Low","Medium","High","Critical"}
MODES=("rules","A","B","rules+A","rules+B")
def ratio(k,n):
    if not n:
        return None
    p=k/n
    z=1.959963984540054
    d=1+z*z/n
    center=(p+z*z/(2*n))/d
    half=z*math.sqrt(p*(1-p)/n+z*z/(4*n*n))/d
    return {"value":p,"wilson95":[max(0.,center-half),min(1.,center+half)]}

def validate_prediction(p):
    if set(p)!={"risk","status","truncated"} or p["risk"] not in VALID or type(p["truncated"]) is not bool:
        raise ValueError("Invalid prediction")
    if p["status"] not in {"complete","unknown","timeout","invalid","crash","error"}:
        raise ValueError("Invalid status")
    if (p["status"]=="complete") != (p["risk"]!="Unknown"):
        raise ValueError("Unknown/status mismatch")

def hit(p):
    return p["risk"] in {"High","Critical"}

def summary(rows):
    counts=Counter()
    for truth,p in rows:
        validate_prediction(p)
        if p["risk"]=="Unknown":
            counts["unknown"]+=1
            counts["unknown_positive"]+=int(truth)
            counts["timeout"]+=int(p["status"]=="timeout")
        counts[("tp" if truth else "fp") if hit(p) else ("fn" if truth else "tn")]+=1
    tp,tn,fp,fn,unknown=[counts[k] for k in ("tp","tn","fp","fn","unknown")]
    total=tp+tn+fp+fn
    # Operational non-alerts include Unknown. The separate covered-only report
    # prevents a client that never answers from appearing accurate.
    recall=ratio(tp,tp+fn)
    fpr=ratio(fp,tn+fp)
    return dict(n=total,tp=tp,tn=tn,fp=fp,fn=fn,unknown=unknown,timeout=counts["timeout"],
        unknown_positive=counts["unknown_positive"],matrix_actual_by_predicted=[[tn,fp],[fn,tp]],
        coverage=ratio(total-unknown,total),accuracy=ratio(tp+tn,total),
        accuracy_covered=ratio(tp+tn-(unknown-counts["unknown_positive"]),total-unknown),
        recall=recall,precision=ratio(tp,tp+fp),fpr=fpr,
        f1=(2*tp/(2*tp+fp+fn) if 2*tp+fp+fn else None),
        simulated_per_10000=[{"prevalence":v,
         "correct_alerts":10000*v*recall["value"] if recall else None,
         "false_alerts":10000*(1-v)*fpr["value"] if fpr else None}
         for v in (.001,.01)])

def threshold(dev, scores, *,partition):
    # Higher scores imply greater risk. Missing results are always non-alerts.
    if partition!="dev" or set(dev)!=set(scores):
        raise ValueError("Only aligned development scores are accepted")
    known={s for s in scores.values() if s is not None}
    if not all(type(s) in (float,int) and math.isfinite(s) for s in known):
        raise ValueError("Non-finite score")
    negatives=sum(v is False for v in dev.values())
    positives=sum(v is True for v in dev.values())
    if not negatives or not positives or positives+negatives!=len(dev):
        raise ValueError("Both classes required")
    choices=[]
    for t in known:
        predicted=[k for k,s in scores.items() if s is not None and s>=t]
        tp=sum(dev[k] for k in predicted)
        fp=len(predicted)-tp
        if fp*100<=negatives and tp:
            choices.append((tp,-fp,t))
    if not choices:
        return None
    tp,neg_fp,t=max(choices)
    return dict(threshold=t,recall=tp/positives,fpr=-neg_fp/negatives,goal_met=tp*10>=positives*9)

def evaluate(labels, runs):
    if set(runs)!=set(MODES) or not labels or any(set(run)!=set(labels) for run in runs.values()):
        raise ValueError("Unaligned cases or missing variant")
    out={}
    for mode,pred in runs.items():
        by={}
        for k,r in labels.items():
            if r["class"] not in SIZES or r["language"] not in LANG:
                raise ValueError("Invalid reference")
            for key in ["all","lang/"+r["language"],"class/"+r["class"],
                         "truncated/"+str(pred[k]["truncated"])]+["tag/"+s for s in sorted(set(r["categories"]))]:
                by.setdefault(key,[]).append((r["class"] in POSITIVE,pred[k]))
        out[mode]={key:summary(group) for key,group in by.items()}
    out["different_alerts"]=sorted(k for k in labels if hit(runs["A"][k])!=hit(runs["B"][k]))
    out["different_risks"]=sorted(k for k in labels if runs["A"][k]["risk"]!=runs["B"][k]["risk"])
    return out
