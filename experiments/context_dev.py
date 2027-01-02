"""Synthetic paired controls only. No mailbox, dataset or arbitrary text argument."""
import argparse
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from bank import TAGS, bank

PIN = "e84735f2b2352c1e6abaf3583e6f948d0306b1ef7683bdbbc3b9ddef645bb78c"
A0 = 0.180238
METHODS = ("paragraph", "paragraph_pool", "joined", "joined_pool")
FILLER = {"cs": "Zápis z porady je v archivu.", "en": "The meeting notes are on file.",
          "sk": "Zápis zo schôdze je v archíve."}


@dataclass(frozen=True)
class Case:
    topic: str
    lang: str
    positive: bool
    long: bool
    text: str


def cases():
    source = Path(__file__).with_name("context-dev-v1.txt").read_text(encoding="utf8")
    if hashlib.sha256(source.encode()).hexdigest() != PIN:
        raise ValueError("Unexpected context fixture")
    seen = {s.casefold() for groups in bank().values() for group in groups for s in group}
    pairs = {(tag, lang) for tag in TAGS for lang in FILLER}
    result = []
    for line in source.splitlines():
        tag, lang, subject, intro, risk, ordinary = line.split("|")
        if (tag, lang) not in pairs or any(not s.strip() for s in line.split("|")):
            raise ValueError("Invalid pair")
        pairs.remove((tag, lang))
        for positive, end in ((True, risk), (False, ordinary)):
            for long in (False, True):
                parts = [subject, intro]
                if long:
                    parts.append(" ".join([FILLER[lang]] * 32))
                text = "\n".join([*parts, end])
                if text.casefold() in seen or end.casefold() in seen:
                    raise ValueError("Repeated control")
                seen.add(text.casefold())
                result.append(Case(tag, lang, positive, long, text))
            seen.add(end.casefold())
    if pairs:
        raise ValueError("Missing controls")
    return sorted(result, key=lambda case: hashlib.sha256(case.text.encode()).digest())


def checked(raw, controls):
    if not raw or len(raw) > 65536:
        raise ValueError("Invalid size")
    rows = json.loads(raw.decode("ascii"))
    if type(rows) != list or len(rows) != len(controls):
        raise ValueError("Invalid count")
    for case, row in zip(controls, rows, strict=True):
        if type(row) != list or len(row) != len(METHODS):
            raise ValueError("Invalid methods")
        for entry in row:
            if type(entry) != list or len(entry) != 3:
                raise ValueError("Invalid entry")
            tag, score, chunks = entry
            if (type(tag) != int or not 0 <= tag < len(TAGS)
                    or type(score) not in (int, float) or not -2 <= score <= 2
                    or type(chunks) != int or not 1 <= chunks <= 128):
                raise ValueError("Invalid score")
        counts = [entry[2] for entry in row]
        if (counts[::2] != counts[1::2] or
                (min(counts) < 2 if case.long else counts != [3, 3, 1, 1])):
            raise ValueError("Unexpected segmentation")
    return rows


def infer(args, controls):
    from minilm_box import profile, stage, run
    payload = json.dumps([c.text for c in controls]).encode("ascii")
    with profile() as (sid, identity), tempfile.TemporaryDirectory() as work:
        root = Path(work)
        stage(root, args.archives, args.models, identity, args.variant)
        raw, _ = run(root / "python.exe", ["-I", "-B", "minilm_worker.py", args.variant,
                                         "context-v1"], sid, payload=payload, timeout=240)
        return checked(raw, controls)


def calibrate(scores, held_out):
    training = [(c.positive, score) for c, score in scores.items()
                if not c.long and c.topic != held_out]
    negatives = sum(not label for label, _ in training)
    choices = []
    for threshold in {score for _, score in training}:
        tp = sum(p and s >= threshold for p, s in training)
        fp = sum(not p and s >= threshold for p, s in training)
        if tp and negatives and 20 * fp <= negatives:
            choices.append((tp, -fp, threshold))
    return max(choices)[2] if choices else None


def proportion(n, total):
    if not total:
        return None
    z = 1.959963984540054
    p = n / total
    center = n + z*z/2
    radius = z * (n * (1-p) + z*z/4)**0.5
    return [round(x, 6) for x in (p, max(0, (center-radius)/(total+z*z)),
                                  min(1, (center+radius)/(total+z*z)))]


def metrics(decisions):
    tp = sum(c.positive and hit is True for c, hit in decisions.items())
    tn = sum(not c.positive and hit is False for c, hit in decisions.items())
    fp = sum(not c.positive and hit is True for c, hit in decisions.items())
    fn = sum(c.positive and hit is False for c, hit in decisions.items())
    total = len(decisions)
    positives = sum(c.positive for c in decisions)
    negatives = total - positives
    known = tp + tn + fp + fn
    return dict(tp=tp, tn=tn, fp=fp, fn=fn, unknown=total-known,
                operational_misses=positives-tp, coverage=proportion(known, total),
                accuracy=proportion(tp+tn, known), precision=proportion(tp, tp+fp),
                recall=proportion(tp, positives), fpr=proportion(fp, negatives),
                f1=round(2*tp/(tp+fp+positives), 6) if tp+fp+positives else None,
                simulated_per_10000={str(n): [round(n*tp/positives, 2),
                                               round((10000-n)*fp/negatives, 2)]
                                     for n in (10, 100) if positives and negatives})


def report(controls, rows, variant):
    result = {}
    for method, index in [("A0", 0), *zip(METHODS, range(len(METHODS)))]:
        scores = {c: row[index][1] for c, row in zip(controls, rows, strict=True)}
        thresholds = {t: A0 if method == "A0" else calibrate(scores, t) for t in TAGS}
        decisions = {c: None if thresholds[c.topic] is None else s >= thresholds[c.topic]
                     for c, s in scores.items()}
        if method == "A0":
            original = decisions
        groups = {}
        for long, name in [(False, "short"), (True, "long")]:
            subset = {c: hit for c, hit in decisions.items() if c.long == long}
            groups[name] = dict(
                total=metrics(subset),
                by_language={l: metrics({c: h for c, h in subset.items() if c.lang == l})
                             for l in FILLER},
                by_topic={t: metrics({c: h for c, h in subset.items() if c.topic == t})
                          for t in TAGS},
                changed=sorted(f"{c.topic}/{c.lang}/{int(c.positive)}"
                               for c, h in subset.items() if h != original[c]))
        result[method] = dict(thresholds=thresholds, **groups)
    return dict(variant=variant, fixture=PIN, methods=result,
                scores=[dict(topic=c.topic, lang=c.lang, risk=c.positive, long=c.long,
                             values=dict(zip(METHODS, row, strict=True)))
                        for c, row in zip(controls, rows, strict=True)])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archives", type=Path)
    parser.add_argument("models", type=Path)
    parser.add_argument("--variant", choices=("int8", "fp32"), required=True)
    args = parser.parse_args()
    controls = cases()
    rows = infer(args, controls)
    print(json.dumps(report(controls, rows, args.variant), allow_nan=False, indent=2))


if __name__ == "__main__":
    main()
