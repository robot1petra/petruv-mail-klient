"""Join frozen decisions to pinned v2 labels offline. No message or model I/O."""
import argparse
from collections import Counter, defaultdict
import json
from math import sqrt, isfinite
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import holdout

LEVELS = ("Unknown", "Low", "Medium", "High", "Critical")
FAILURES = ("unknown", "timeout", "invalid", "crash", "error")


def proportion(k, n):
    if not n:
        return None
    z = 1.959963984540054
    p = k / n
    center = (k + z*z/2) / (n + z*z)
    half = z * sqrt(k*(1-p) + z*z/4) / (n + z*z)
    return dict(value=p, wilson95=[0 if k == 0 else center-half, 1 if k == n else center+half])


def dev_threshold(truth, scores, *, partition):
    """Select on development cases only. Include failed cases in denominators."""
    if partition != "dev" or truth.keys() != scores.keys():
        raise ValueError("Aligned development results required")
    if any(type(v) is not bool for v in truth.values()):
        raise ValueError("Expected boolean labels")
    n = sum(truth.values())
    m = len(truth) - n
    if not n or not m:
        raise ValueError("Both classes required")
    bins = defaultdict(Counter)
    for key, value in scores.items():
        if value is not None:
            if type(value) not in (int, float) or not isfinite(value):
                raise ValueError("Invalid score")
            bins[value][truth[key]] += 1
    best = None
    tp = fp = 0
    for value in sorted(bins, reverse=True):
        tp += bins[value][True]
        fp += bins[value][False]
        if 20 * fp > m:
            break
        if tp and (not best or tp > best["tp"]):
            best = dict(threshold=value, tp=tp, fp=fp, recall=tp/n, fpr=fp/m,
                        meets_60=5*tp >= 3*n, meets_90=10*tp >= 9*n)
    return best


def validate(p):
    if (type(p) is not dict or set(p) != {"status", "risk", "truncated"}
            or type(p["truncated"]) is not bool or p["risk"] not in LEVELS
            or p["status"] not in ("complete", *FAILURES)
            or (p["status"] == "complete") != (p["risk"] != "Unknown")):
        raise ValueError("Invalid decision")


def alert(p):
    return p["risk"] in ("High", "Critical")


def union(rule, model):
    # A known alert survives a failed check. Without an alert, missing
    # evidence keeps the combination unknown. Raw component failures remain.
    risk = max(rule["risk"], model["risk"], key=LEVELS.index)
    failed = [p["status"] for p in (rule, model) if p["status"] != "complete"]
    status = "complete"
    if failed and not (alert(rule) or alert(model)):
        status = "timeout" if "timeout" in failed else failed[0]
        risk = "Unknown"
    return dict(risk=risk, status=status, truncated=rule["truncated"] or model["truncated"])


def metrics(rows):
    counts = Counter()
    for truth, p in rows:
        validate(p)
        counts[p["status"]] += 1
        if p["risk"] == "Unknown":
            counts["missed_unknown"] += int(truth)
        counts[("tp" if truth else "fp") if alert(p) else ("fn" if truth else "tn")] += 1
    tn, fp, fn, tp = (counts[k] for k in ("tn", "fp", "fn", "tp"))
    n = tn + fp + fn + tp
    known = counts["complete"]
    unknown = n - known
    missed = counts["missed_unknown"]
    return dict(n=n, tp=tp, tn=tn, fp=fp, fn=fn, matrix=[[tn, fp], [fn, tp]],
                unknown=unknown, missed_unknown=missed,
                failures={k: counts[k] for k in FAILURES},
                coverage=proportion(known, n), accuracy=proportion(tp+tn, n),
                covered_accuracy=proportion(tp+tn-(unknown-missed), known),
                precision=proportion(tp, tp+fp), recall=proportion(tp, tp+fn),
                fpr=proportion(fp, fp+tn),
                f1=2*tp/(2*tp+fp+fn) if 2*tp+fp+fn else None)


def evaluate(labels, runs):
    if (not labels or set(runs) not in ({"rules", "A"}, {"rules", "A", "B"})
            or any(run.keys() != labels.keys() for run in runs.values())):
        raise ValueError("Incomplete or unaligned runs")
    modes = dict(runs)
    for run in runs.values():
        for p in run.values():
            validate(p)
    for name in ("A", "B"):
        if name in runs:
            modes["rules+"+name] = {k: union(runs["rules"][k], runs[name][k]) for k in labels}
    report = {}
    for mode, decisions in modes.items():
        groups = defaultdict(list)
        errors = {"fp": [], "fn": []}
        for key in sorted(labels):
            label, p = labels[key], decisions[key]
            truth = label["class"] in holdout.RISK
            if truth != alert(p):
                errors["fn" if truth else "fp"].append(key)
            names = ["all", "truncated/"+str(p["truncated"])]
            names.extend(s+"/"+label[s] for s in ("language", "class", "family", "campaign"))
            names.extend("tag/"+s for s in set(label["categories"]))
            for name in names:
                groups[name].append((truth, p))
        by = {k: metrics(group) for k, group in groups.items()}
        overall = by["all"]
        simulation = [dict(prevalence=v,
                           correct_alerts=10000*v*overall["recall"]["value"],
                           false_alerts=10000*(1-v)*overall["fpr"]["value"])
                      for v in (.001, .01)] if overall["recall"] and overall["fpr"] else None
        report[mode] = dict(groups=by, error_ids=errors, simulated_per_10000=simulation)
    diff = None
    if "B" in runs:
        diff = {k: sorted(i for i in labels if f(runs["A"][i]) != f(runs["B"][i]))
                for k, f in (("alerts", alert), ("risks", lambda p: p["risk"]))}
    return dict(modes=report, differences_ab=diff)


def unique(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("Duplicate JSON field")
    return result


def read_limited(path):
    with path.open("rb") as stream:
        raw = stream.read(4_194_305)
    if len(raw) > 4_194_304:
        raise ValueError("File too large")
    return raw


def offline(labels, decisions, config_sha256):
    pins = json.loads(holdout.source("holdout-v2-manifest.json"))["sha256"]
    raw = read_limited(decisions)
    data = json.loads(raw, object_pairs_hook=unique)
    if (not re.fullmatch("[a-f0-9]{64}", config_sha256)
            or type(data) is not dict or set(data) != {"config_sha256", "input_sha256", "runs"}
            or data["config_sha256"] != config_sha256 or data["input_sha256"] != pins["test.jsonl"]
            or type(data["runs"]) is not dict or not all(type(r) is dict for r in data["runs"].values())):
        raise ValueError("Unexpected configuration or input")
    answers = read_limited(labels)
    if holdout.digest(answers) != pins["test-labels.jsonl"]:
        raise ValueError("Unexpected labels")
    references = {row["id"]: row for row in map(json.loads, answers.splitlines())}
    return dict(config_sha256=config_sha256, decisions_sha256=holdout.digest(raw),
                sha256=pins, **evaluate(references, data["runs"]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("labels", type=Path)
    parser.add_argument("decisions", type=Path)
    parser.add_argument("config_sha256")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    result = offline(args.labels, args.decisions, args.config_sha256)
    with args.output.open("xb") as stream:
        stream.write(holdout.encode(result))
