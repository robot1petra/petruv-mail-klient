"""Development-only analysis of a global false-positive budget across categories."""

import math
from bank import TAGS
from corpus import POSITIVE
from evaluate import summary,threshold

def hits(scores,limits):
    return {tag for tag in TAGS if scores[tag]>limits[tag]}

def select(truth,rows,*,partition):
    if (partition!="dev" or set(rows)!=set(truth) or not truth or
        any(type(v)!=bool for v in truth.values()) or not all(
        set(row)==set(TAGS) and all(type(x) in (float,int) and math.isfinite(x) and -2<=x<=2
                                   for x in row.values()) for row in rows.values())):
        raise ValueError("Invalid development scores")
    negatives=[k for k in sorted(truth) if not truth[k]]
    if not negatives or len(negatives)==len(rows) or len(negatives)>=200:
        raise ValueError("Requires both labels and fewer than 200 negatives")
    # At most one negative may trigger *any* category on this small pilot.
    # A non-maximum cannot change any cutoff. Ties remain non-alerts.
    candidates=[None]
    if len(negatives)>=100:
        candidates.extend(sorted({max(negatives,key=lambda k:rows[k][tag]) for tag in TAGS}))
    best=None
    for exempt in candidates:
        limits={tag:max(rows[k][tag] for k in negatives if k!=exempt) for tag in TAGS}
        alerts={k for k,row in rows.items() if hits(row,limits)}
        tp=sum(truth[k] for k in alerts)
        fp=len(alerts)-tp
        rank=(tp,-fp)
        if 100*fp<=len(negatives) and (best is None or rank>best[0]):
            best=(rank,limits)
    return best[1]

def classify(labels,scores):
    truth={k:r["class"] in POSITIVE for k,r in labels.items()}
    if set(scores)!=set(labels):
        raise ValueError("Misaligned cases")
    def fold(held_out):
        train={k:v for k,v in truth.items() if k not in held_out}
        limits=select(train,{k:scores[k] for k in train},partition="dev")
        maxima={k:max(row.values()) for k,row in scores.items()}
        single=threshold(train,{k:maxima[k] for k in train},partition="dev")
        ids=held_out or truth
        global_hits={k:{max(scores[k],key=scores[k].get)}
                       if single and maxima[k]>=single["threshold"] else set() for k in ids}
        return limits,{k:hits(scores[k],limits) for k in ids},global_hits,single
    def metrics(alarms):
        pairs=[(truth[k],dict(status="complete",risk="High" if tags else "Low",truncated=False))
               for k,tags in alarms.items()]
        stats=summary(pairs)
        matches=sum(bool(set(labels[k]["categories"]) & tags) for k,tags in alarms.items() if truth[k])
        return {key:stats[key] for key in ("tp","tn","fp","fn","recall","fpr")}|{
            "tp_with_matching_category":matches,
            "goal_met":stats["recall"] is not None and stats["fpr"] is not None and
                       stats["recall"]["value"]>=.90 and stats["fpr"]["value"]<=.01}
    limits,alarms,global_hits,_=fold(set())
    report=dict(limits=limits,fitted=metrics(alarms),global_fit=metrics(global_hits))
    for field in ("family","language"):
        predictions={}
        breakdown={}
        global_predictions={}
        missing=[]
        for value in sorted({r[field] for r in labels.values()}):
            ids={k for k,r in labels.items() if r[field]==value}
            _,subset,global_hits,single=fold(ids)
            if single is None:
                missing.append(value)
            global_predictions.update(global_hits)
            predictions.update(subset)
            breakdown[value]=metrics(subset)
        report["held_out_"+field]=dict(all=metrics(predictions),groups=breakdown,
                                       global_result=metrics(global_predictions),
                                       no_global_threshold=missing)
    return report
