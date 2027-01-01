"""Run with the probe built from box_probe.rs on Windows."""
import os
from pathlib import Path
import shutil
import socket
import sys
import tempfile
from appcontainer import profile, grant, run

def check(probe):
    with profile() as (sid,identity), tempfile.TemporaryDirectory() as tmp,socket.socket() as listener:
        root=Path(tmp)/"worker"
        root.mkdir()
        (root/"control.bin").write_bytes(b"synthetic")
        (root.parent/"private.bin").write_bytes(b"synthetic")
        exe=root/"probe.exe"
        shutil.copyfile(probe,exe)
        grant(root,identity)
        listener.bind(("127.0.0.1",0))
        listener.listen(2)
        listener.settimeout(3)
        port=listener.getsockname()[1]
        with socket.create_connection(listener.getsockname(),timeout=2):
            listener.accept()[0].close()
        os.environ["PETR_MAIL_SYNTHETIC_MARKER"]="test"
        try:
            out,_=run(exe,[str(port)],sid,10)
        finally:
            del os.environ["PETR_MAIL_SYNTHETIC_MARKER"]
        fields=out.split()
        if len(fields)!=5:
            raise RuntimeError("Missing probe result")
        print("loopback result",fields[-1])
        listener.settimeout(.5)
        try:
            listener.accept()[0].close()
            raise RuntimeError("Unexpected loopback connection")
        except socket.timeout:
            pass
        listener.settimeout(3)
        with socket.create_connection(listener.getsockname(),timeout=2):
            listener.accept()[0].close()
        for label,value in zip(("read","write denied","private denied","environment filtered"),fields):
            print(label,value==b"true")
        received,_=run(exe,["pipe"],sid,10,payload=b"Z"*524288)
        if received.strip()!=b"received":
            raise RuntimeError("Bad pipe transmission")
        print("bounded input received")
        try:
            run(exe,["timeout"],sid,1,payload=b"Z"*524288)
        except TimeoutError:
            print("timeout enforced")
        else:
            raise RuntimeError("Timeout not enforced")
        if fields[:4]!=[b"true"]*4 or fields[4] not in {b"denied",b"timed_out"}:
            raise RuntimeError("Confinement test failed")

if __name__=="__main__":
    check(Path(sys.argv[1]))
