"""Run a trusted Petr Mail AI-B probe against isolated CPU workers. Synthetic only."""
import argparse
import json
from pathlib import Path
import struct
import subprocess
import tempfile
import threading
from qwen_batch import build, batch
from qwen_box import profile, stage

def read_request(pipe):
    header=pipe.read(4)
    if len(header)!=4:
        raise ValueError("Missing client frame")
    size,=struct.unpack("<I",header)
    if not 1<=size<=32768:
        raise ValueError("Client frame size")
    raw=pipe.read(size)
    if len(raw)!=size:
        raise ValueError("Short client frame")
    obj=json.loads(raw)
    if (not isinstance(obj,dict) or set(obj)!={"subject","body"} or
        any(not isinstance(s,str) or not s.strip() for s in obj.values())):
        raise ValueError("Client request schema")
    return obj["subject"]+"\n"+obj["body"]

def probe(client,worker,sid):
    with subprocess.Popen([str(client.resolve(strict=True)),"--probe-qwen"],
                          stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL) as proc:
        watchdog=threading.Timer(300,proc.kill)
        watchdog.start()
        try:
            for index in range(4):
                message=read_request(proc.stdout)
                if index==3:
                    response=b'{"risk":"Low","unexpected":true}'
                else:
                    stats,rows=batch(worker,sid,[message])
                    row=rows[0]
                    if row["status"]!="complete" or row["truncated"]!=(index==2):
                        raise ValueError("Unexpected control result")
                    response=json.dumps({k:row[k] for k in ("risk","categories","requested_action")},
                                        separators=(",",":")).encode("ascii")
                    print(json.dumps(dict(case=index+1,load_ms=stats["load_ms"],
                                          prefix_ms=stats["prefix_ms"],input_ms=row["input_ms"],
                                          generation_ms=row["generation_ms"],truncated=row["truncated"],
                                          risk=row["risk"])),flush=True)
                proc.stdin.write(struct.pack("<I",len(response))+response)
                proc.stdin.flush()
            if proc.wait(timeout=12)!=0 or proc.stdout.read(1):
                raise ValueError("Client rejected result or repeated a request")
            print("PASS  Three isolated inferences, invalid response, four cached reopens.")
        finally:
            watchdog.cancel()
            if proc.poll() is None:
                proc.kill()

def main():
    parser=argparse.ArgumentParser()
    for arg in ("client","models","sdk","compiler"):
        parser.add_argument(arg,type=Path)
    args=parser.parse_args()
    with profile() as (sid,identity), tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        stage(args.models,root,identity)
        worker=build(root,args.sdk,args.compiler)
        probe(args.client,worker,sid)

if __name__=="__main__":
    main()
