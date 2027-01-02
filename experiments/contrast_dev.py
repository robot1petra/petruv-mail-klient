"""Reference-only MiniLM comparison on pinned synthetic development fixtures."""
import argparse
import hashlib
import html
import json
from pathlib import Path
import re
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from context_dev import A0, Case, FILLER, PIN, calibrate, cases, metrics
from bank import PIN as BANK_PIN

METHODS = ("A0", "mean_pair", "ridge_pair", "ridge_class", "weighted_pair", "tail_only")
DATA = "6297738a10b1feed98de840a572aa0c2f2417a0f2019a638049f222217efd6e1"
LABELS = "d040c48926aef53ac94759530e449a8d4b64329acf562b973c8ba938b8fe2cf6"


def pinned(path, digest):
    with path.open("rb") as stream:
        raw = stream.read(1048577)
    if len(raw) > 1048576 or hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError("Unexpected synthetic pilot file")
    return [json.loads(line) for line in raw.splitlines()]


def pilot(folder):
    labels = {row["id"]: row for row in pinned(folder / "dev-labels.jsonl", LABELS)}
    result = []
    for row in pinned(folder / "dev.jsonl", DATA):
        label = labels.pop(row["id"])
        risk = label["class"] in {"classic", "impersonation", "no_link"}
        body = row["body"]
        if row["format"] == "html":
            match = re.fullmatch(r"<p>([^<>]+)</p><p>([^<>]+)</p>", body)
            if not match:
                raise ValueError("Unexpected synthetic paragraph")
            body = html.unescape("\n".join(match.groups()))
        result.append(Case(label["family"], label["language"], risk, False,
                           row["subject"] + "\n" + body))
    if labels or len(set(result)) != 210 or sum(c.positive for c in result) != 90:
        raise ValueError("Invalid pilot")
    return result


def checked(raw, controls, methods=METHODS):
    if not raw or len(raw) > 65536:
        raise ValueError("Invalid response size")
    rows = json.loads(raw.decode("ascii"))
    if type(rows) != list or len(rows) != len(controls):
        raise ValueError("Invalid response count")
    for row, c in zip(rows, controls, strict=True):
        if (type(row) != list or len(row) != len(methods)+1
                or type(row[0]) != int or not (2 if c.long else 1) <= row[0] <= 128
                or any(type(x) not in (int, float) or not -2 <= x <= 2 for x in row[1:])):
            raise ValueError("Invalid score")
    return rows


def infer(args, controls):
    from minilm_box import profile, stage, run
    payload = json.dumps([c.text for c in controls]).encode("ascii")
    with profile() as (sid, identity), tempfile.TemporaryDirectory() as work:
        root = Path(work)
        sizes = stage(root, args.archives, args.models, identity, args.variant)
        raw, _ = run(root / "python.exe", ["-I", "-B", "minilm_worker.py", args.variant,
                                         "contrast-v1"], sid, payload=payload, timeout=240)
        return checked(raw, controls), sizes


def evaluate(scores, thresholds):
    decisions = {c: None if thresholds[c.topic] is None else score >= thresholds[c.topic]
                 for c, score in scores.items()}
    return dict(total=metrics(decisions),
                languages={l: metrics({c: h for c, h in decisions.items() if c.lang == l})
                           for l in FILLER},
                thresholds=thresholds)


def ordering(scores):
    by_key = {(c.topic, c.lang, c.positive): score for c, score in scores.items()}
    if len(by_key) != len(scores) or len(scores) % 2:
        raise ValueError("Invalid pairing")
    delta = [score - by_key[t, l, False] for (t, l, risk), score in by_key.items() if risk]
    if len(delta) * 2 != len(scores):
        raise ValueError("Unpaired cases")
    return dict(correct=sum(x > 0 for x in delta), tied=sum(x == 0 for x in delta),
                reversed=sum(x < 0 for x in delta))


def compare(controls, rows, paired, methods=METHODS):
    if len(set(controls)) != len(controls) or not paired.issubset(controls):
        raise ValueError("Missing or repeated controls")
    groups = {"short": [c for c in controls if c in paired and not c.long],
              "long": [c for c in controls if c in paired and c.long],
              "pilot": [c for c in controls if c not in paired]}
    result = {}
    for i, method in enumerate(methods, 1):
        all_scores = {c: row[i] for c, row in zip(controls, rows, strict=True)}
        subset = {name: {c: all_scores[c] for c in group}
                  for name, group in groups.items() if group}
        output = {}
        for name, scores in subset.items():
            train = subset["short"] if name == "long" else scores
            topics = sorted({c.topic for c in scores})
            thresholds = {t: calibrate(train, t) for t in topics}
            output[name] = evaluate(scores, thresholds)
            if name in ("short", "long"):
                output[name]["ordering"] = ordering(scores)
            if method == "A0":
                output[name + "_fixed"] = evaluate(scores, dict.fromkeys(topics, A0))
            if name == "pilot":
                cutoff = calibrate(subset["short"], None)
                output["short_to_pilot"] = evaluate(scores, dict.fromkeys(topics, cutoff))
        result[method] = output
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archives", type=Path)
    parser.add_argument("models", type=Path)
    parser.add_argument("--variant", choices=("int8", "fp32"), required=True)
    parser.add_argument("--pilot", type=Path, help="Optional pinned synthetic development directory")
    args = parser.parse_args()
    paired = cases()
    controls = paired + (pilot(args.pilot) if args.pilot else [])
    controls.sort(key=lambda c: hashlib.sha256(c.text.encode()).digest())
    rows, sizes = infer(args, controls)
    result = dict(variant=args.variant, bank=BANK_PIN, paired=PIN, sizes=sizes,
                  methods=compare(controls, rows, set(paired)),
                  scores=[dict(id=hashlib.sha256(c.text.encode()).hexdigest(), chunks=row[0],
                               scores=dict(zip(METHODS, row[1:], strict=True)))
                          for c, row in zip(controls, rows, strict=True)])
    if args.pilot:
        result.update(pilot=DATA, pilot_labels=LABELS)
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
