"""#122. Family-held-out rehearsal on pinned synthetic development cases only."""
import argparse
import html
import os
from pathlib import Path
import re
os.environ.update(OPENBLAS_NUM_THREADS="1", MKL_NUM_THREADS="1", OMP_NUM_THREADS="1")
import numpy as np
from compare_dev import parse, read_a
from corpus import digest, encode, POSITIVE
from technical_pilot import pinned

A0 = "cbf4ebd5a9d0782430097bc66bec7fb4c4b71370c31464869d279475f52a93d8"
TEXT = "333ecafa06e7f6c293c86c5d8eb4fbb44f9dfeeab82db50e93f34609f688878b"
L2 = 0.01
STEPS = 300


def pool(chunks):
    # All paragraphs contribute. Add a dedicated representation for the closing passage.
    if chunks.ndim != 2 or not len(chunks) or not np.isfinite(chunks).all():
        raise ValueError("invalid chunks")
    return np.concatenate([chunks.mean(axis=0), chunks[-1]]).astype(np.float64)


def logistic(x, y, predict):
    if set(y) != {0, 1} or not np.isfinite(x).all():
        raise ValueError("both classes and finite input required")
    # Deterministic full-batch class-balanced logistic regression, unpenalized bias.
    weights = np.where(y, 0.5 / y.sum(), 0.5 / (len(y) - y.sum()))
    beta = np.zeros(x.shape[1])
    bias = 0.0
    for _ in range(STEPS):
        prob = 1 / (1 + np.exp(-np.clip(x @ beta + bias, -40, 40)))
        residual = (prob - y) * weights
        beta -= x.T @ residual + L2 * beta
        bias -= residual.sum()
    return predict @ beta + bias


def cutoff(y, scores):
    if set(y) != {0, 1} or not np.isfinite(scores).all():
        raise ValueError("bad validation set")
    # Highest recall at <=5% FPR, then fewer false alerts, then stricter cutoff.
    options = []
    for t in np.unique(scores):
        selected = scores >= t
        tp = int(y[selected].sum())
        fp = int(selected.sum()) - tp
        if tp and 20 * fp <= len(y) - y.sum():
            options.append((tp, -fp, float(t)))
    return max(options)[2] if options else None


def negative_cutoff(y, scores):
    # Sensitivity check: use only the permitted number of false alerts.
    negatives = np.sort(scores[y == 0])[::-1]
    if not len(negatives) or not np.isfinite(negatives).all():
        raise ValueError("invalid negative scores")
    return float(np.nextafter(negatives[len(negatives) // 20], np.inf))


RULES = "80e6612db556701c32ad2a0d3fb3d9db1638b10c597368f8e8fc088e37ba3bfa"
TREE = dict(objective="binary", deterministic=True, force_col_wise=True, seed=122,
            num_threads=1, num_leaves=5, min_data_in_leaf=10, learning_rate=0.1,
            lambda_l2=1.0, verbosity=-1)


def trees(x, y, predict):
    import lightgbm as lgb
    if set(y) != {0, 1} or not np.isfinite(x).all():
        raise ValueError("invalid training set")
    weights = np.where(y, 0.5 / y.sum(), 0.5 / (len(y) - y.sum())) * len(y)
    train = lgb.Dataset(x, label=y, weight=weights)
    model = lgb.train(TREE, train, num_boost_round=30)
    return model.predict(predict, raw_score=True, num_threads=1)


def technical_features(raw, keys):
    if digest(raw) != RULES:
        raise ValueError("unapproved technical pilot")
    data = parse(raw)
    if set(keys) != set(data):
        raise ValueError("wrong membership")
    return np.array([[data[k]["risk"] != "Low", data[k]["truncated"],
                      len(data[k]["reasons"])] for k in keys], dtype=float)


def hard_examples(y, family, a0):
    # Within this fit only, withhold each negative family before calibrating A0.
    hard = np.zeros(len(y), dtype=bool)
    for group in sorted(set(family[y == 0])):
        selected = family == group
        train = ~selected
        if set(y[train]) != {0, 1}:
            continue
        point = cutoff(y[train], a0[train])
        if point is not None:
            hard |= selected & (y == 0) & (a0 >= point)
    return hard


def folds(x, y, family, a0, fit_model=logistic, upweight=False):
    def score(fit, predict):
        indexes = np.flatnonzero(fit)
        if upweight:
            hard = hard_examples(y[fit], family[fit], a0[fit])
            indexes = np.repeat(indexes, 1 + 2 * hard)
        return fit_model(x[indexes], y[indexes], x[predict])

    for group in sorted(set(family)):
        test = family == group
        train = ~test
        calibration = np.full(len(y), np.nan)
        for inner in sorted(set(family[train])):
            valid = family == inner
            fit = train & ~valid
            calibration[valid] = score(fit, valid)
        yield (group, np.flatnonzero(test), score(train, test),
               cutoff(y[train], calibration[train]), cutoff(y[train], a0[train]),
               negative_cutoff(y[train], calibration[train]))


def summarize(rows, labels):
    def counts(keys):
        truth = {k for k in keys if labels[k]["class"] in POSITIVE}
        alerts = {k for k in keys if rows[k]["alert"]}
        return dict(n=len(keys), uncalibrated=sum(rows[k]["threshold"] is None for k in keys),
                    positives=len(truth), tp=len(alerts & truth),
                    fp=len(alerts - truth), negatives=len(keys)-len(truth))
    totals = {"all": counts(set(rows))}
    for field in ("language", "class", "family"):
        totals[field] = {v: counts({k for k in rows if labels[k][field] == v})
                         for v in sorted({item[field] for item in labels.values()})}
    return totals


def run(dataset, models, baseline, technical=None):
    texts = {}
    for line in pinned(dataset, "dev.jsonl").splitlines():
        item = parse(line)
        body = item["body"]
        if item["format"] == "html":
            body = html.unescape(re.sub(r"<[^>]*>", " ", body))
        texts[item["id"]] = item["subject"] + "\n" + body
    labels = {row["id"]: row for row in map(parse, pinned(dataset, "dev-labels.jsonl").splitlines())}
    if set(labels) != set(texts) or len(labels) != 210 or digest(encode(texts)) != TEXT:
        raise ValueError("wrong development projection")
    raw = (baseline / "scores.jsonl").read_bytes()
    if digest(raw) != A0:
        raise ValueError("expected pinned INT8 rehearsal scores")
    original, cuts = read_a(baseline, labels)
    margins = {r["id"]: max(r["margins"].values()) for r in map(parse, raw.splitlines())}
    keys = sorted(labels)
    from minilm_cpu import Encoder
    encoder = Encoder(models, True)
    vectors = [encoder.encode(texts[k]) for k in keys]
    x = np.stack([pool(v) for v in vectors])
    y = np.array([int(labels[k]["class"] in POSITIVE) for k in keys])
    family = np.array([labels[k]["family"] for k in keys])
    a0 = np.array([margins[k] for k in keys])
    rows = {name: {} for name in ("A0_original", "A0_5pct", "A1_5pct", "A1_negative_control")}
    for group, indexes, scores, cut, base, neg in folds(x, y, family, a0):
        for i, score in zip(indexes, scores, strict=True):
            k = keys[i]
            rows["A0_original"][k] = dict(score=margins[k], threshold=cuts[group],
                                           alert=original[k]["risk"] == "High")
            for name, value, point in (("A0_5pct", margins[k], base), ("A1_5pct", float(score), cut),
                                       ("A1_negative_control", float(score), neg)):
                rows[name][k] = dict(score=value, threshold=point,
                                     alert=point is not None and value >= point)
    if technical is not None:
        signals = technical_features(technical.read_bytes(), keys)
        for name, matrix, model, upweight in (
            ("A2", x, trees, False),
            ("A2_rules", np.column_stack((x, signals)), trees, False),
            ("A1_hard", x, logistic, True),
            ("A2_hard", x, trees, True),
        ):
            rows[name] = {}
            rows[name + "_negative_control"] = {}
            for _, indexes, scores, cut, _, neg in folds(matrix, y, family, a0, model, upweight):
                for i, score in zip(indexes, scores, strict=True):
                    for suffix, point in (("", cut), ("_negative_control", neg)):
                        rows[name + suffix][keys[i]] = dict(
                            score=float(score), threshold=point,
                            alert=point is not None and float(score) >= point)
    if any(set(data) != set(labels) for data in rows.values()):
        raise ValueError("incomplete predictions")
    report = dict(rehearsal_only=True, partition="dev", l2=L2, steps=STEPS, seed=None,
                input_sha256=TEXT, a0_sha256=A0, max_chunks=max(map(len, vectors)),
                metrics={name: summarize(data, labels) for name, data in rows.items()})
    if technical is not None:
        report["outer_hard_counts"] = {
            str(group): int(hard_examples(y[family != group], family[family != group],
                                          a0[family != group]).sum())
            for group in sorted(set(family))}
    return report, rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for arg in ("dataset", "models", "baseline", "output"):
        parser.add_argument(arg, type=Path)
    parser.add_argument("--technical", type=Path, help="also fit A2 with and without rule output")
    args = parser.parse_args()
    args.output.mkdir()
    report, predictions = run(args.dataset, args.models, args.baseline, args.technical)
    if args.technical:
        report.update(tree=TREE, rounds=30, technical_sha256=RULES)
    for name, data in predictions.items():
        (args.output / (name + ".json")).write_bytes(encode(data))
    (args.output / "summary.json").write_bytes(encode(report))
    for name, metrics in report["metrics"].items():
        print(name, metrics["all"])
