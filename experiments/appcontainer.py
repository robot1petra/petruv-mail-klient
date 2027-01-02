"""Windows-only AppContainer for fixed MiniLM controls with anonymous input and output pipes."""
import ctypes as c
from ctypes import wintypes as w
from contextlib import ExitStack, contextmanager
import msvcrt
import os
from pathlib import Path
import subprocess
import threading

P,D,S,W=c.c_void_p,w.DWORD,c.c_size_t,w.LPCWSTR
K=c.WinDLL("kernel32",use_last_error=True)
A=c.WinDLL("advapi32",use_last_error=True)
U=c.WinDLL("userenv",use_last_error=True)
PROFILE="PetrMail.MiniLMControls.v1"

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
        PROFILE,"Petr Mail MiniLM controls","Synthetic offline controls",None,0,c.byref(sid))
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
                cpu_ms=round((times[2].value+times[3].value)/10000,3))

def finish_worker(process,job):
    # Closing a kill-on-close job alone is asynchronous. Keep both handles
    # until Windows releases the executable and DLL mappings in the stage.
    status=wait(process,0)
    if status==0:
        return
    if status!=258:
        raise OSError("Cannot query isolated worker")
    require(api(K,"TerminateJobObject",w.BOOL,P,D)(job,1))
    if wait(process,5000)!=0:
        raise OSError("Isolated worker did not stop")

def run(exe,args,sid,timeout=120,payload=b"",stats=None,*,pending=None):
    if pending is not None and (payload or args!=["-I","-B","minilm_worker.py","int8","reader-v1"]):
        raise ValueError("Invalid pending request")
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
        # The full-precision comparison needs extra memory during graph initialization.
        full_precision = (args[:4] == ["-I", "-B", "minilm_worker.py", "fp32"]
                          or args == ["-I", "-B", "action_worker.py", "fp32"])
        budget=2048 if full_precision else 1024
        limits=Limits(flags=0x2000|0x100|8,active=1,memory=budget*1024*1024)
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
        stack.callback(finish_worker,proc.process,job)
        for f in (stdin,stdout,stderr):
            f.close()
        verify_token(proc.process,sid)
        in_job=w.BOOL()
        require(api(K,"IsProcessInJob",w.BOOL,P,P,P)(proc.process,job,c.byref(in_job)))
        if not in_job.value:
            raise OSError("Job missing")
        streams={}
        def drain(key,reader,limit):
            data=bytearray()
            while len(data)<=limit:
                chunk=reader.read(4096)
                if not chunk:
                    streams[key]=bytes(data)
                    return
                data.extend(chunk)
            reader.close()
        threads=[threading.Thread(target=drain,args=spec,daemon=True)
                 for spec in (("out",out,921600 if args==["-I","-B","minilm_worker.py","int8","prepare-bank-v1"] else 65536),("err",err,131072))]

        if api(K,"ResumeThread",D,P)(proc.thread)!=1:
            raise OSError("Cannot resume")
        if pending is not None:
            # One fresh, verified job per message. No message is sent while idle.
            payload=pending.result()
            if payload is None:
                return b"",b""
            if not isinstance(payload,bytes) or not 0<len(payload)<=524288:
                raise ValueError("Invalid frame")
        def send():
            with sender:
                data=memoryview(payload)
                try:
                    while data:
                        count=sender.write(data)
                        if not count:
                            return
                        data=data[count:]
                    streams["sent"]=True
                except OSError:
                    return
        threads.append(threading.Thread(target=send,daemon=True))
        for t in threads:
            t.start()
        status=wait(proc.process,int(timeout*1000))
        if status:
            finish_worker(proc.process,job)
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
        return streams["out"],streams["err"]

def grant(root,identity):
    # Grant read/execute only on fresh copies to this specific AppContainer.
    subprocess.run([str(Path(os.environ["SystemRoot"])/"System32"/"icacls.exe"),str(root),
                    "/grant","*"+identity+":(OI)(CI)(RX)"],check=True,capture_output=True)
