"""Run the Rust rule engine only against pinned, synthetic development inputs."""
import argparse
import json
from pathlib import Path
import subprocess
from corpus import digest,encode
from evaluate import VALID

def pinned(folder,name):
    if name not in ("dev.jsonl","dev-labels.jsonl"):
        raise ValueError("Development only")
    pins=json.loads(Path(__file__).with_name("rehearsal-manifest.json").read_bytes())["sha256"]
    raw=(folder/name).read_bytes()
    if digest(raw)!=pins[name]:
        raise ValueError("Synthetic input mismatch")
    return raw

def score(exe,folder):
    raw=pinned(folder,"dev.jsonl")
    ids={json.loads(line)["id"] for line in raw.splitlines()}
    result=subprocess.run([str(exe.resolve(strict=True)),"--ignored","--exact",
                           "phishing::pilot::score_dev","--nocapture"],
                           input=raw,capture_output=True,check=True,timeout=60)
    rows={}
    for line in result.stdout.splitlines():
        if not line.startswith(b"PILOT "):
            continue
        row=json.loads(line[6:])
        key=row.pop("id")
        if (key in rows or key not in ids or set(row)!={"risk","truncated","reasons"}
            or row["risk"] not in VALID or type(row["truncated"])!=bool or
            not isinstance(row["reasons"],list)):
            raise ValueError("Unexpected technical result")
        rows[key]=row
    if len(rows)!=210 or set(rows)!=ids:
        raise ValueError("Incomplete technical results")
    return rows

if __name__=="__main__":
    p=argparse.ArgumentParser()
    for arg in ("test_exe","dataset","output"):
        p.add_argument(arg,type=Path)
    args=p.parse_args()
    data=score(args.test_exe,args.dataset)
    with args.output.open("xb") as file:
        file.write(encode(data))
