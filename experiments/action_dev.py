"""Evaluate sentence references only on pinned synthetic development cases."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import sys
import tempfile

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))
import contrast_dev as dev
from action_worker import PIN, actions

METHODS = ("A0", "weighted_pair", "action_pair", "action_class", "blend", "unweighted")


def controls(folder):
    paired = dev.cases()
    items = paired + (dev.pilot(folder) if folder else [])
    phrases = {s.casefold() for pair in actions() for s in pair}
    if any(s in c.text.casefold() for c in items for s in phrases):
        raise ValueError("Reference overlaps development data")
    items.sort(key=lambda c: hashlib.sha256(c.text.encode()).digest())
    return items, set(paired)


def sentence_text(text):
    # The pinned controls always have a one-line subject. Repeated, identical
    # sentences cannot change the maximum of independent segment scores.
    subject, sep, body = text.partition("\n")
    if not sep or not subject.strip() or not body.strip():
        raise ValueError("Missing subject or body")
    sentences = re.split(r"(?<=[.!?])\s+", " ".join(body.split()))
    return "\n".join([subject, *dict.fromkeys(sentences)])


def infer(args, items):
    from minilm_box import profile, stage, run
    payload = json.dumps([sentence_text(c.text) if args.sentences else c.text
                          for c in items]).encode("ascii")
    with profile() as (sid, identity), tempfile.TemporaryDirectory() as work:
        root = Path(work)
        for name in ("action_worker.py", "actions-v1.txt"):
            shutil.copyfile(ROOT / name, root / name)
        sizes = stage(root, args.archives, args.models, identity, args.variant)
        raw, _ = run(root / "python.exe", ["-I", "-B", "action_worker.py", args.variant],
                     sid, payload=payload, timeout=240)
        return dev.checked(raw, items, METHODS), sizes


def layouts(items):
    import textwrap
    short = [c for c in items if not c.long]
    variants = []
    for c in short:
        subject, intro, end = c.text.splitlines()
        for body in (intro + " " + end, intro + "\n" + textwrap.fill(end, width=36,
                     break_long_words=False, break_on_hyphens=False)):
            variants.append(dev.Case(c.topic, c.lang, c.positive, False, subject + "\n" + body))
    return short, variants


def stress(short, rows, variants, samples, methods):
    if len(samples) != 2 * len(short) or len(variants) != len(samples):
        raise ValueError("Missing layout sample")
    for i, method in enumerate(METHODS, 1):
        output = methods[method]
        for mode, name in enumerate(("joined_body", "wrapped_body")):
            scores = {c: row[i] for c, row in zip(short, samples[mode::2], strict=True)}
            if len(scores) != len(short):
                raise ValueError("Duplicate control")
            for suffix in (("", "_fixed") if method == "A0" else ("",)):
                thresholds = output["short" + suffix]["thresholds"]
                result = dev.evaluate(scores, thresholds)
                result["ordering"] = dev.ordering(scores)
                changed = []
                for c in short:
                    t = thresholds[c.topic]
                    if t is not None and (scores[c] >= t) != (rows[c][i] >= t):
                        changed.append(hashlib.sha256(c.text.encode()).hexdigest())
                result["flipped_ids"] = changed
                result["modified"] = sum(c.text != v.text for c, v in
                                         zip(short, variants[mode::2], strict=True))
                output[name + suffix] = result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archives", type=Path)
    parser.add_argument("models", type=Path)
    parser.add_argument("--variant", choices=("int8", "fp32"), required=True)
    parser.add_argument("--pilot", type=Path)
    parser.add_argument("--layouts", action="store_true")
    parser.add_argument("--sentences", action="store_true")
    args = parser.parse_args()
    items, paired = controls(args.pilot)
    rows, sizes = infer(args, items)
    result = dict(variant=args.variant, bank=dev.BANK_PIN, actions=PIN, paired=dev.PIN,
                  sizes=sizes, methods=dev.compare(items, rows, paired, METHODS),
                  scores=[dict(id=hashlib.sha256(c.text.encode()).hexdigest(), chunks=row[0],
                               scores=dict(zip(METHODS, row[1:], strict=True)))
                          for c, row in zip(items, rows, strict=True)])
    result["segmentation"] = "sentences" if args.sentences else "paragraphs"
    if args.layouts:
        short, variants = layouts([c for c in items if c in paired])
        samples, _ = infer(args, variants)
        stress(short, dict(zip(items, rows, strict=True)), variants, samples, result["methods"])
    if args.pilot:
        result.update(pilot=dev.DATA, pilot_labels=dev.LABELS)
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
