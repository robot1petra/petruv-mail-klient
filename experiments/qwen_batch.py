"""Development-only local Qwen CPU worker with a fixed, reusable system prefix."""
import argparse
import time
import html
import json
from pathlib import Path
import re
import struct
import subprocess
import tempfile
from corpus import digest,encode
from qwen_cpu import ROOT,SYSTEM,CASES,SCHEMA,checked,context
from qwen_box import profile,run,stage

REVISION="2836c22f36f803f83b7bf6804f52f3d8ace96562"
HEADERS={
  "ggml-alloc.h": "d759012aa9a7ec0bc9b23a690d17bb42d56d839b2131d7ac3e65d45f764eac84",
  "ggml-opt.h": "3586de1bc8a934b5c72339e2b6937b0641e8f149b512231e666f67de0736eea2",
  "gguf.h": "108cb431b4e2c04e1ff1f1f21a8588a019da7d1f24ceca610d0d1ff0e24769fa",
  "llama.h": "5709e3079e193accfc386c84cd7b0955aab0aa24278c50ef276efc4c33172191",
  "ggml-cpu.h": "316279e004cdeb8e6ef78599acb602bf79a8abdf897fed9fd1914808c1518c6e",
  "ggml-backend.h": "9c6ae50c00c698b4433166dc2e938863c84245a57ab2db4c99601466d8b80482",
  "ggml.h": "08e576b8622d7b44f1c790ff0b64caa986c557e977c350a9e9df999ecd1ac159"
}
HEADER="<|im_start|>system\n"+SYSTEM+"<|im_end|>\n<|im_start|>user\n"

def grammar():
    props=json.loads(SCHEMA.read_bytes())["properties"]
    lit=json.dumps
    def choices(values):
        return " | ".join(lit(lit(v)) for v in values)
    return "\n".join([
        "root ::= "+lit('{"risk":')+" risk "+lit(',"categories":[')+' (tag ("," tag){0,4})? '+
        lit('],"requested_action":')+' action "}"',
        "risk ::= "+choices(props["risk"]["enum"]),
        "tag ::= "+choices(props["categories"]["items"]["enum"]),
        "action ::= "+choices(props["requested_action"]["enum"])])+"\n"

def build(root,sdk,compiler):
    with tempfile.TemporaryDirectory() as tmp:
        work=Path(tmp)
        for name,pin in HEADERS.items():
            src=(sdk/name).read_bytes()
            if digest(src)!=pin:
                raise ValueError("Header mismatch")
            (work/name).write_bytes(src)
        (work/"rules.h").write_text("#define HEADER "+json.dumps(HEADER)+"\n#define GRAMMAR "+
                                    json.dumps(grammar())+"\n",encoding="ascii")
        exe=root/"qwen-worker.exe"
        subprocess.run([str(compiler.resolve(strict=True)),"-O2","-std=c17","-Werror",
                        "-Wno-deprecated-declarations","-I",str(work),str(ROOT/"qwen_worker.c"),
                        str(root/"llama.dll"),str(root/"ggml.dll"),str(root/"ggml-base.dll"),
                        "-ladvapi32","-o",str(exe)],check=True)
        return exe

def frame(text):
    prompt,truncated=context(text)
    data=prompt.removeprefix(HEADER).split("<|im_end|>",1)[0].encode("utf-8")
    if not data or len(data)>3840 or b"<" in data:
        raise ValueError("Input boundary")
    return struct.pack("<I",len(data))+data,truncated

def batch(exe,sid,texts):
    packets=[frame(t) for t in texts]
    if not 1<=len(packets)<=210:
        raise ValueError("Batch size")
    stats={}
    raw,_=run(exe,[],sid,timeout=60+len(packets)*15,
              payload=b"".join(p for p,_ in packets)+bytes(4),stats=stats)
    lines=raw.splitlines()
    if len(lines)!=len(packets)+1:
        raise ValueError("Wrong result count")
    def duration(value):
        if not value.isdigit() or len(value)>7 or int(value)>1000*(60+len(packets)*15):
            raise ValueError("Invalid worker timing")
        return int(value)
    load,prefix=map(duration,lines[0].split())
    results=[]
    for row,(_,short) in zip(lines[1:],packets,strict=True):
        prompt,generated,data=row.split(b" ",2)
        try:
            decision=checked(data.decode("ascii"))
            decision["status"]="unknown" if decision["risk"]=="Unknown" else "complete"
        except (ValueError,RecursionError):
            decision=dict(risk="Unknown",categories=[],requested_action="unknown",status="invalid")
        results.append(dict(**decision,truncated=short,input_ms=duration(prompt),generation_ms=duration(generated)))
    return dict(load_ms=load,prefix_ms=prefix,**stats),results

def development(folder):
    raw=(folder/"dev.jsonl").read_bytes()
    if digest(raw)!=json.loads((ROOT/"rehearsal-manifest.json").read_bytes())["sha256"]["dev.jsonl"]:
        raise ValueError("Only pinned synthetic development cases are allowed")
    texts={}
    for line in raw.splitlines():
        row=json.loads(line)
        body=row["body"]
        if row["format"]=="html":
            body=html.unescape(re.sub(r"<[^>]*>"," ",body))
        texts[row["id"]]=row["subject"]+"\n"+body
    if len(texts)!=210:
        raise ValueError("Invalid cases")
    return texts

def pilot(exe,sid,texts,output):
    output.mkdir(exist_ok=False,parents=True)
    ids=list(texts)
    (output/"inputs.sha256").write_text(digest(encode(texts)),encoding="ascii")
    for start in range(0,len(ids),42):
        keys=ids[start:start+42]
        try:
            stats,rows=batch(exe,sid,[texts[k] for k in keys])
        except (ValueError,OSError) as exc:
            status="timeout" if isinstance(exc,TimeoutError) else "error"
            stats={"failure":status}
            rows=[dict(status=status,risk="Unknown",categories=[],requested_action="unknown",
                       truncated=frame(texts[k])[1],input_ms=None,generation_ms=None) for k in keys]
        with (output/f"batch-{start}.json").open("xb") as f:
            f.write(encode(dict(stats=stats,results=dict(zip(keys,rows,strict=True)))))
        print(start,len(rows),stats,flush=True)

def main():
    p=argparse.ArgumentParser()
    for key in ("models","sdk","compiler"):
        p.add_argument(key,type=Path)
    p.add_argument("--dev",type=Path)
    p.add_argument("--output",type=Path)
    p.add_argument("--idle",action="store_true")
    args=p.parse_args()
    if args.idle and args.dev:
        p.error("Idle probe and development scoring are separate runs")
    if bool(args.dev)!=bool(args.output):
        p.error("Supply --dev and --output together")
    with profile() as (sid,identity), tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        stage(args.models,root,identity)
        exe=build(root,args.sdk,args.compiler)
        if args.idle:
            stats={}
            start=time.monotonic()
            out,_=run(exe,[],sid,timeout=390,payload=frame(CASES[0])[0],stats=stats,idle=True)
            elapsed=time.monotonic()-start
            if len(out.splitlines())!=2 or checked(out.splitlines()[1].split(b" ",2)[2].decode("ascii"))["risk"]!="Low":
                raise ValueError("Invalid idle control")
            if not 299<=stats["after_response_s"]<=320:
                raise ValueError("Idle deadline missed")
            print(json.dumps(dict(wall_s=elapsed,**stats)))
            return
        if args.dev:
            pilot(exe,sid,development(args.dev),args.output)
            return
        stats,rows=batch(exe,sid,[*CASES,CASES[0]])
        print(stats,rows)
        if any(row["status"]!="complete" for row in rows):
            raise ValueError("Incomplete control")
        for key in ("risk","categories","requested_action"):
            if rows[0][key]!=rows[-1][key]:
                raise ValueError("Cross-message contamination")

if __name__=="__main__":
    main()
