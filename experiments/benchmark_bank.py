"""Measure isolated A0 preparation with and without a pinned public matrix."""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import statistics
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reader_a0 as reader
from minilm_box import CASES

PAYLOADS = [json.dumps([case]).encode("ascii") for case in CASES]


def trial(archives, models, cache):
    with reader.profile() as (sid, identity), tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        start = time.perf_counter()
        sizes = reader.stage(root, archives, models, identity, "int8")
        staged = time.perf_counter()
        reused = reader.prepare(root, sid, cache)
        ready = time.perf_counter()
        matrix = hashlib.sha256((root/"bank.f32").read_bytes()).hexdigest()
        scores = []
        for payload in PAYLOADS:
            raw, _ = reader.run(root/"python.exe",
                                ["-I", "-B", "minilm_worker.py", "int8", "reader-v1"],
                                sid, payload=payload, timeout=90)
            scores.append(reader.result(raw))
            if len(scores) == 1:
                first = time.perf_counter()
        return dict(reused=reused, matrix=matrix, scores=hashlib.sha256(b"".join(scores)).hexdigest(),
                    stage_ms=round((staged-start)*1000, 2), prepare_ms=round((ready-staged)*1000, 2),
                    first_ms=round((first-start)*1000, 2), **sizes)


def measure(archives, models, count):
    if not 1 <= count <= 20:
        raise ValueError("Invalid repeat count")
    rows = []
    with tempfile.TemporaryDirectory() as tmp:
        cache = Path(tmp)
        for i in range(count):
            # One cold preparation seeds only a temporary benchmark folder.
            for cold in ((True, False) if i % 2 == 0 else (False, True)):
                target = cache if not rows or not cold else None
                row = trial(archives, models, target)
                if (row["matrix"] != reader.BANK_SHA or row["reused"] == cold
                        or (rows and row["scores"] != rows[0]["scores"])):
                    raise ValueError("Cannot verify cache hit or score equivalence on this system")
                rows.append(dict(pair=i+1, **row))
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archives", type=Path)
    parser.add_argument("models", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--count", type=int, default=5)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    rows = measure(args.archives, args.models, args.count)
    summary = {mode: {k: statistics.median(r[k] for r in rows if r["reused"] == flag)
                      for k in ("stage_ms", "prepare_ms", "first_ms")}
               for flag, mode in ((False, "fresh"), (True, "reused"))}
    with (args.output/"results.csv").open("x", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=rows[0].keys())
        writer.writeheader()
        writer.writerows(rows)
    report = dict(recipe=reader.RECIPE_SHA, inputs=hashlib.sha256(b"".join(PAYLOADS)).hexdigest(),
                  cases=len(PAYLOADS), median_ms=summary, rows=rows)
    (args.output/"results.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(summary))
