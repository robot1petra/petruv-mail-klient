"""Windows-only AppContainer for fixed Qwen controls. No mailbox input."""
import ctypes as c
from ctypes import wintypes as w
from contextlib import ExitStack, contextmanager
import hashlib
import io
import json
import msvcrt
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import time
import zipfile
from assets import verified
from qwen_cpu import CASES, SCHEMA, context, checked, timings

P,D,S,W=c.c_void_p,w.DWORD,c.c_size_t,w.LPCWSTR
K=c.WinDLL("kernel32",use_last_error=True)
A=c.WinDLL("advapi32",use_last_error=True)
U=c.WinDLL("userenv",use_last_error=True)
PROFILE="PetrMail.QwenControls.v1"

class Caps(c.Structure):
    _fields_=[("sid",P),("capabilities",P),("count",D),("reserved",D)]
class Startup(c.Structure):
    _fields_=[("cb",D),("reserved",P),("desktop",P),("title",P),
              ("coords",D*7),("flags",D),("show",w.WORD),("size",w.WORD),("data",P),
              ("stdin",P),("stdout",P),("stderr",P),("attributes",P)]
class Process(c.Structure):
    _fields_=[("process",P),("thread",P),("pid",D),("tid",D)]
class Limits(c.Structure):
    _fields_=[("time",c.c_int64*2),("flags",D),("minimum",S),("maximum",S),
              ("active",D),("affinity",S),("priority",D),("scheduling",D),
              ("io",c.c_uint64*6),("memory",S),("job_memory",S),("peak",S),("job_peak",S)]

def api(lib,name,ret,*args):
    f=getattr(lib,name)
    f.argtypes=args
    f.restype=ret
    return f

def require(result):
    if not result:
        raise c.WinError(c.get_last_error())
    return result

close=api(K,"CloseHandle",w.BOOL,P)
wait=api(K,"WaitForSingleObject",D,P,D)
info=api(A,"GetTokenInformation",w.BOOL,P,D,P,D,P)
init=api(K,"InitializeProcThreadAttributeList",w.BOOL,P,D,D,P)
update=api(K,"UpdateProcThreadAttribute",w.BOOL,P,D,S,P,S,P,P)
create=api(K,"CreateProcessW",w.BOOL,W,P,P,P,w.BOOL,D,P,W,P,P)

@contextmanager
def profile():
    sid=P()
    hr=api(U,"CreateAppContainerProfile",c.c_long,W,W,W,P,D,P)(
        PROFILE,"Petr Mail Qwen controls","Synthetic offline controls",None,0,c.byref(sid))
    if hr & 0xffffffff == 0x800700b7:
        hr=api(U,"DeriveAppContainerSidFromAppContainerName",c.c_long,W,P)(PROFILE,c.byref(sid))
    if hr<0 or not sid.value:
        raise OSError("Profile unavailable")
    try:
        raw=P()
        require(api(A,"ConvertSidToStringSidW",w.BOOL,P,P)(sid,c.byref(raw)))
        try:
            yield sid,c.wstring_at(raw)
        finally:
            api(K,"LocalFree",P,P)(raw)
    finally:
        api(A,"FreeSid",P,P)(sid)

def verify_token(process,sid):
    token=P()
    require(api(A,"OpenProcessToken",w.BOOL,P,D,P)(process,8,c.byref(token)))
    try:
        def query(kind):
            buf=c.create_string_buffer(4096)
            size=D()
            require(info(token,kind,buf,c.sizeof(buf),c.byref(size)))
            return buf
        # TokenIsAppContainer, TokenCapabilities, TokenAppContainerSid.
        if D.from_buffer(query(29)).value!=1 or D.from_buffer(query(30)).value!=0:
            raise OSError("Unexpected capabilities")
        owner=query(31)
        if not api(A,"EqualSid",w.BOOL,P,P)(sid,P.from_buffer(owner)):
            raise OSError("Unexpected profile")
    finally:
        close(token)

class Memory(c.Structure):
    _fields_=[("size",D),("faults",D),("peak_working_set",S),("working_set",S),
              ("pool",S*4),("commit",S),("peak_commit",S),("private",S)]

def metrics(handle):
    mem=Memory(size=c.sizeof(Memory))
    require(api(K,"K32GetProcessMemoryInfo",w.BOOL,P,P,D)(handle,c.byref(mem),mem.size))
    times=[c.c_uint64() for _ in range(4)]
    require(api(K,"GetProcessTimes",w.BOOL,P,P,P,P,P)(handle,*(c.byref(x) for x in times)))
    return dict(peak_working_set=mem.peak_working_set,peak_commit=mem.peak_commit,
                cpu_ms=round((times[2].value+times[3].value)/10000,3),working_set=mem.working_set,
                private_bytes=mem.private)

def run(exe,args,sid,timeout=120,payload=b"",stats=None,idle=False):
    if not isinstance(payload,bytes) or len(payload)>524288:
        raise ValueError("Invalid frame")
    with ExitStack() as stack:
        # Anonymous pipes only. No console, inherited files, shell or parent PATH.
        def pipe():
            r,wfd=os.pipe()
            return stack.enter_context(os.fdopen(r,"rb",0)),stack.enter_context(os.fdopen(wfd,"wb",0))
        stdin,sender=pipe()
        out,stdout=pipe()
        err,stderr=pipe()
        handles=(P*3)(*(msvcrt.get_osfhandle(f.fileno()) for f in (stdin,stdout,stderr)))
        for h in handles:
            os.set_handle_inheritable(h,True)
        job=P(require(api(K,"CreateJobObjectW",P,P,W)(None,None)))
        stack.callback(close,job)
        limits=Limits(flags=0x2000|0x100|8,active=1,memory=2500000000)
        require(api(K,"SetInformationJobObject",w.BOOL,P,D,P,D)(
            job,9,c.byref(limits),c.sizeof(limits)))
        size=S()
        init(None,3,0,c.byref(size))
        attrs=c.create_string_buffer(size.value)
        require(init(attrs,3,0,c.byref(size)))
        stack.callback(api(K,"DeleteProcThreadAttributeList",None,P),attrs)
        caps=Caps(sid,None,0,0)
        for key,obj in [(0x20009,caps),(0x20002,handles),(0x2000d,job)]:
            require(update(attrs,0,key,c.byref(obj),c.sizeof(obj),None,None))
        startup=Startup(cb=c.sizeof(Startup),flags=0x100,stdin=handles[0],stdout=handles[1],
                        stderr=handles[2],attributes=c.addressof(attrs))
        proc=Process()
        env=c.create_unicode_buffer("".join(k+"="+os.environ[k]+"\0" for k in
            ["ALLUSERSPROFILE","APPDATA","LOCALAPPDATA","ProgramData","ProgramFiles",
             "SystemDrive","SystemRoot","TEMP","TMP","USERPROFILE","windir"] if k in os.environ))
        cmd=c.create_unicode_buffer(subprocess.list2cmdline([str(exe),*args]))
        # CREATE_SUSPENDED, CREATE_NO_WINDOW, EXTENDED_STARTUPINFO_PRESENT, Unicode environment.
        require(create(str(exe),cmd,None,None,True,0x08080404,env,str(exe.parent),
                       c.byref(startup),c.byref(proc)))
        stack.callback(close,proc.process)
        stack.callback(close,proc.thread)
        for f in (stdin,stdout,stderr):
            f.close()
        verify_token(proc.process,sid)
        in_job=w.BOOL()
        require(api(K,"IsProcessInJob",w.BOOL,P,P,P)(proc.process,job,c.byref(in_job)))
        if not in_job.value:
            raise OSError("Job missing")
        streams={}
        answered=[]
        def drain(key,reader,limit):
            data=bytearray()
            while len(data)<=limit:
                chunk=reader.read(4096)
                if not chunk:
                    streams[key]=bytes(data)
                    return
                data.extend(chunk)
                if idle and key=="out" and not answered and data.count(b"\n")>=2:
                    answered.append(time.monotonic())
                    stats["loaded"]=metrics(proc.process)
            reader.close()
        threads=[threading.Thread(target=drain,args=spec,daemon=True)
                 for spec in (("out",out,65536),("err",err,131072))]

        if api(K,"ResumeThread",D,P)(proc.thread)!=1:
            raise OSError("Cannot resume")
        def send():
            with sender:
                data=memoryview(payload)
                try:
                    while data:
                        count=sender.write(data)
                        if not count:
                            return
                        data=data[count:]
                    if idle:
                        wait(proc.process,int(timeout*1000))
                    streams["sent"]=True
                except OSError:
                    return
        threads.append(threading.Thread(target=send,daemon=True))
        for t in threads:
            t.start()
        status=wait(proc.process,int(timeout*1000))
        if status:
            require(api(K,"TerminateJobObject",w.BOOL,P,D)(job,1))
            wait(proc.process,5000)
        for t in threads:
            t.join(2)
        if status==258:
            raise TimeoutError("Worker timeout")
        if status or len(streams)!=3:
            raise OSError("Worker failure")
        code=D()
        require(api(K,"GetExitCodeProcess",w.BOOL,P,P)(proc.process,c.byref(code)))
        if code.value:
            raise OSError("Worker exit",code.value)
        if stats is not None:
            stats.update(metrics(proc.process))
            if idle and answered:
                stats["after_response_s"]=round(time.monotonic()-answered[0],3)
        return streams["out"],streams["err"]

def stage(directory,root,identity):
    archive=verified(directory,"llama-b13880-bin-win-cpu-x64.zip")
    name="qwen3-1.7b-q4_k_m.gguf"
    source=verified(directory,name)
    import shutil
    shutil.copyfile(source,root/name)
    verified(root,name)
    # Read the small runtime archive once and extract only the verified bytes.
    manifest=json.loads(Path(__file__).with_name("models.json").read_bytes())
    expected,=[r["sha256"] for r in manifest if r["file"]==archive.name]
    data=archive.read_bytes()
    if hashlib.sha256(data).hexdigest()!=expected:
        raise ValueError("Archive changed")
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        for entry in z.namelist():
            if entry in {"llama-completion.exe","llama-completion-impl.dll","llama.dll",
                         "llama-common.dll","ggml-base.dll","ggml.dll","libomp.dll","mtmd.dll"} or (
                          entry.startswith("ggml-cpu-") and entry.endswith(".dll")):
                if Path(entry).name!=entry:
                    raise ValueError("Invalid archive")
                raw=z.read(entry)
                with (root/entry).open("xb") as f:
                    f.write(raw)
                if hashlib.sha256(raw).digest()!=hashlib.sha256((root/entry).read_bytes()).digest():
                    raise ValueError("Staging failure")
    (root/"schema.json").write_bytes(SCHEMA.read_bytes())
    grant(root,identity)
    return root/"llama-completion.exe"

def grant(root,identity):
    # Grant read/execute only on fresh copies to this specific AppContainer.
    subprocess.run([str(Path(os.environ["SystemRoot"])/"System32"/"icacls.exe"),str(root),
                    "/grant","*"+identity+":(OI)(CI)(RX)"],check=True,capture_output=True)

def control(exe,sid,index,timeout=120):
    prompt,truncated=context(CASES[index])
    args=["--offline","--no-conversation","--no-display-prompt","--no-escape","--reasoning","off",
          "--color","off","--seed","42","--temp","0","--device","none","-t","2","-c","4096",
          "-n","256","--no-context-shift","-m","qwen3-1.7b-q4_k_m.gguf","--json-schema-file",
          "schema.json","-p",prompt]
    start=time.perf_counter()
    out,err=run(exe,args,sid,timeout)
    decision=checked(out.decode("utf8").strip().removesuffix("[end of text]").rstrip())
    return dict(case=index,truncated=truncated,wall_ms=round((time.perf_counter()-start)*1000),
                **timings(err),**decision)

def smoke(directory,count):
    index=0
    try:
        with profile() as (sid,identity), tempfile.TemporaryDirectory() as tmp:
            exe=stage(directory,Path(tmp),identity)
            for index in range(count):
                result=control(exe,sid,index)
                if result["risk"]=="Unknown":
                    raise ValueError("Unclassified")
                print(json.dumps(result),flush=True)
        return True
    except (OSError,ValueError,subprocess.SubprocessError,zipfile.BadZipFile,RecursionError) as failure:
        status="timeout" if isinstance(failure,TimeoutError) else "error"
        print(json.dumps(dict(case=index,risk="Unknown",status=status)),flush=True)
        return False

if __name__=="__main__":
    import argparse
    parser=argparse.ArgumentParser()
    parser.add_argument("directory",type=Path)
    parser.add_argument("--count",type=int,choices=range(1,len(CASES)+1),default=len(CASES))
    args=parser.parse_args()
    raise SystemExit(0 if smoke(args.directory,args.count) else 1)
