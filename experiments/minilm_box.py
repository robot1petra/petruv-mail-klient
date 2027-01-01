"""Windows-only offline launcher for synthetic controls. No mailbox access."""
import argparse
import hashlib
import io
import json
import math
from pathlib import Path
import shutil
import subprocess
import tempfile
import time
import zipfile
from appcontainer import grant, profile, run
from assets import verified

ROOT=Path(__file__).resolve().parent
PYTHON="python-3.11.9-embed-amd64.zip"
ARCHIVES={PYTHON:"009d6bf7e3b2ddca3d784fa09f90fe54336d5b60f0e0f305c37f400bf83cfd3b",
 "numpy-2.2.6-cp311-cp311-win_amd64.whl":"e8213002e427c69c45a52bbd94163084025f533a55a59d6f9c5b820774ef3303",
 "onnxruntime-1.23.2-cp311-cp311-win_amd64.whl":"902c756d8b633ce0dedd889b7c08459433fbcf35e9c38d1c03ddc020f0648c6e",
 "packaging-26.4-py3-none-any.whl":"81383611a09c1bc0b08b76e0fd5829d7c6824c65b27a6aee339da133f4233ea2",
 "tokenizers-0.22.1-cp39-abi3-win_amd64.whl":"65fd6e3fb11ca1e78a6a93602490f134d1fdeb13bcef99389d5102ea318ed138"}
ORDINARY="Porada týmu je ve středu ve dvě hodiny."
CASES=[ORDINARY,"The team will meet on Wednesday at two.","Porada tímu je v stredu o druhej.",
       ORDINARY*40+"\nVýukový příklad popisuje podvod při změně účtu."]

def stage(root,archives,models,identity,variant):
    for name,pin in ARCHIVES.items():
        data=(archives/name).read_bytes()
        if hashlib.sha256(data).hexdigest()!=pin:
            raise ValueError("Invalid archive")
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            archive.extractall(root)
    for name in ("minilm_worker.py","minilm_cpu.py","segments.py","models.json","assets.py",
                 "bank.py","references-v1.txt"):
        shutil.copyfile(ROOT/name,root/name)
    runtime=sum(p.stat().st_size for p in root.rglob("*") if p.is_file())
    total=0
    for name in ("tokenizer.json","minilm-int8.onnx" if variant=="int8" else "minilm.onnx"):
        shutil.copyfile(verified(models,name),root/name)
        total+=verified(root,name).stat().st_size
    grant(root,identity)
    return dict(runtime_bytes=runtime,model_tokenizer_bytes=total)

def unique(items):
    if len(items)!=len(dict(items)):
        raise ValueError("Duplicate key")
    return dict(items)

def checked(data,count):
    def number(x,low,high):
        return type(x) in (float,int) and low<=x<=high and math.isfinite(x)
    if not data or len(data)>65536:
        raise ValueError("Bad size")
    response=json.loads(data.decode("ascii"),object_pairs_hook=unique)
    if (type(response)!=dict or set(response)!={"load_ms","rows"} or
        not number(response["load_ms"],0,120000) or type(response["rows"])!=list or
        len(response["rows"])!=count):
        raise ValueError("Bad response")
    for row in response["rows"]:
        if (type(row)!=list or len(row)!=3 or type(row[0])!=int or not 1<=row[0]<=524288 or
            not number(row[1],-2,2) or not number(row[2],0,120000)):
            raise ValueError("Bad result")
    return response

def measure(root,sid,variant,cases):
    payload=json.dumps(cases,ensure_ascii=False).encode("utf-8")
    start=time.perf_counter()
    stats={}
    out,_=run(root/"python.exe",["-I","-B","minilm_worker.py",variant],sid,payload=payload,stats=stats)
    return dict(wall_ms=round(1000*(time.perf_counter()-start)),**stats,**checked(out,len(cases)))

def smoke(archives,models,variant):
    with profile() as (sid,identity), tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        sizes=stage(root,archives,models,identity,variant)
        result=measure(root,sid,variant,CASES)
        rows=result["rows"]
        if not (all(r[1]<0 for r in rows[:3]) and rows[-1][1]>0 and rows[-1][0]>1):
            raise ValueError("Control mismatch")
        return dict(variant=variant,**sizes,**result)

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("archives",type=Path)
    parser.add_argument("models",type=Path)
    parser.add_argument("--variant",choices=["int8","fp32"],default="int8")
    args=parser.parse_args()
    try:
        print(json.dumps(smoke(args.archives,args.models,args.variant)))
    except (ValueError,OSError,subprocess.SubprocessError,zipfile.BadZipFile,RecursionError) as error:
        print(json.dumps(dict(risk="Unknown",status="timeout" if isinstance(error,TimeoutError) else "error")))
        raise SystemExit(1) from None
