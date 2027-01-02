"""Evaluate A1 on pinned development messages only. The worker receives no test labels."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import sys
import tempfile

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))
import action_dev as action
import contrast_dev as dev
from logistic_worker import METHODS, ROBUST, CURVE, SEEDS, STEPS, L2


def checked(raw, items):
    if not raw or len(raw) > 65536:
        raise ValueError("Invalid response size")
    result = json.loads(raw.decode("ascii"))
    if type(result) != dict or set(result) != {"rows", "hard"}:
        raise ValueError("Invalid response fields")
    ids = result["hard"]
    if (type(ids) != list or any(type(i) != int or not 0 <= i < 345 for i in ids)
            or ids != sorted(set(ids))):
        raise ValueError("Invalid training indices")
    return dev.checked(json.dumps(result["rows"], separators=(",", ":")).encode(),
                       items, METHODS), ids


def digest(item):
    return hashlib.sha256(item.text.encode()).hexdigest()


def sentences(text):
    # A standalone copy of the title must not be joined to the first body sentence.
    subject, body = text.split("\n", 1)
    first, sep, rest = body.partition("\n")
    if sep and first.strip() == subject.strip() and rest.strip():
        body = rest
    import re
    return subject + "\n" + re.sub(r"(?<=[.!?])\s+", "\n", " ".join(body.split()))


def infer(args, items):
    from minilm_box import profile, stage, run
    payload = json.dumps([sentences(c.text) if args.sentences else c.text
                          for c in items]).encode("ascii")
    with profile() as (sid, identity), tempfile.TemporaryDirectory() as work:
        root = Path(work)
        for name in ("logistic_worker.py", "action_worker.py", "actions-v1.txt"):
            shutil.copyfile(ROOT / name, root / name)
        sizes = stage(root, args.archives, args.models, identity, "int8")
        mode = ["curve"] if args.curve else (["robust"] if args.robust else [])
        raw, _ = run(root / "python.exe", ["-I", "-B", "logistic_worker.py", *mode],
                     sid, payload=payload, timeout=600)
        rows, hard = checked(raw, items)
        return rows, hard, sizes


def summarize(items, paired, short, variants, rows, methods_list=METHODS):
    controls, samples = rows[:len(items)], rows[len(items):]
    if len(samples) != 2*len(short) or len(variants) != len(samples):
        raise ValueError("Incomplete layout controls")
    methods = dev.compare(items, controls, paired, methods_list)
    for i, method in enumerate(methods_list, 1):
        output = methods[method]
        for offset, name in enumerate(("joined", "wrapped")):
            scores = {c: row[i] for c, row in zip(short, samples[offset::2], strict=True)}
            for suffix in (("", "_fixed") if method == "A0" else ("",)):
                output[name+suffix] = dev.evaluate(scores, output["short"+suffix]["thresholds"])
        scores = {c: row[i] for c, row in zip(items, controls, strict=True) if c not in paired}
        cutoff = output["short_to_pilot"]["thresholds"]
        output["pilot_by_family"] = {
            t: dev.evaluate({c: v for c, v in scores.items() if c.topic == t}, cutoff)["total"]
            for t in sorted(cutoff)}
    return methods


def snapshot(items, methods, sentences_mode, rows, hard):
    ids = "".join(digest(c) for c in items).encode("ascii")
    header = dict(order=hashlib.sha256(ids).hexdigest(), methods=list(methods),
                  sentences=sentences_mode, steps=STEPS, l2=L2, scale=1000000, hard=hard)
    lines = [json.dumps(header, sort_keys=True, separators=(",", ":"))]
    for row in rows:
        lines.append(json.dumps([row[0], *[round(x*1000000) for x in row[1:]]],
                                separators=(",", ":")))
    return "[" + ",\n".join(lines) + "]\n"


def replay(path, items, methods, sentences_mode):
    with path.open("rb") as stream:
        raw = stream.read(65537)
    if len(raw) > 65536:
        raise ValueError("Oversized score snapshot")
    header, *values = json.loads(raw.decode("ascii"))
    if (type(header) != dict or "hard" not in header
            or any(type(r) != list or not r or any(type(x) != int for x in r) for r in values)):
        raise ValueError("Invalid snapshot")
    rows = [[r[0], *[x/1000000 for x in r[1:]]] for r in values]
    checked_rows, hard = checked(json.dumps(dict(rows=rows, hard=header["hard"]),
                                            separators=(",", ":")).encode(), items)
    if json.loads(snapshot(items, methods, sentences_mode, checked_rows, hard))[0] != header:
        raise ValueError("Snapshot configuration or input mismatch")
    return checked_rows, hard


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("archives", "models", "pilot", "output"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--sentences", action="store_true")
    storage = parser.add_mutually_exclusive_group()
    storage.add_argument("--replay", type=Path)
    storage.add_argument("--save", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--robust", action="store_true")
    mode.add_argument("--curve", action="store_true")
    args = parser.parse_args()
    methods_list = CURVE if args.curve else (ROBUST if args.robust else METHODS)
    items, paired = action.controls(args.pilot)
    short, variants = action.layouts([c for c in items if c in paired])
    if args.replay:
        rows, hard = replay(args.replay, items+variants, methods_list, args.sentences)
        sizes = None
    else:
        rows, hard, sizes = infer(args, items+variants)
    if args.save:
        with args.save.open("x", encoding="ascii", newline="\n") as file:
            file.write(snapshot(items+variants, methods_list, args.sentences, rows, hard))
    outputs = summarize(items, paired, short, variants, rows, methods_list)
    ids = [digest(c) for c in items] + [digest(c) for c in short for _ in range(2)]
    modes = ["original"]*len(items) + ["joined", "wrapped"]*len(short)
    report = dict(variant="int8", bank=dev.BANK_PIN, actions=action.PIN, paired=dev.PIN,
                  pilot=dev.DATA, pilot_labels=dev.LABELS, steps=STEPS, l2=L2,
                  seeds=SEEDS if args.curve else [],
                  methods=outputs, hard_training_indices=hard, sizes=sizes,
                  sentences=args.sentences, robust=args.robust,
                  scores=[dict(id=key, layout=mode, chunks=row[0],
                               scores=dict(zip(methods_list, row[1:], strict=True)))
                          for key, mode, row in zip(ids, modes, rows, strict=True)])
    with args.output.open("x", encoding="utf8") as file:
        json.dump(report, file, allow_nan=False, indent=2)


if __name__ == "__main__":
    main()
