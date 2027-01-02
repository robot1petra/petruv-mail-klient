"""Opt-in local A0 supervisor. No mailbox API, message files or network requests."""
import argparse
from concurrent.futures import Future, ThreadPoolExecutor
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

# Run with python -I -B. Import only the adjacent trusted application modules.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from appcontainer import profile, run
from minilm_box import stage, unique


def result(raw):
    if not 0 < len(raw) <= 8192:
        raise ValueError("invalid result length")
    reply = json.loads(raw.decode("ascii"), object_pairs_hook=unique)
    if type(reply) != dict or set(reply) != {"rows", "prepare_ms", "vector_bytes"}:
        raise ValueError("invalid result")
    rows = reply["rows"]
    if (reply["vector_bytes"] != 600 * 384 * 4 or type(rows) != list or len(rows) != 1
            or type(rows[0]) != list or len(rows[0]) != 15
            or any(type(x) not in (int, float) or not -2 <= x <= 2 for x in rows[0])):
        raise ValueError("invalid score")
    return json.dumps(rows[0], allow_nan=False, separators=(",", ":")).encode("ascii")


def prepare(root, sid):
    # No message is sent for this one-time step. Only the 600 synthetic vectors
    # are kept in the temporary runtime directory until the client exits.
    vectors, _ = run(root/"python.exe",
                     ["-I", "-B", "minilm_worker.py", "int8", "prepare-bank-v1"], sid)
    if len(vectors) != 921600:
        raise ValueError("unexpected reference size")
    with (root/"bank.f32").open("xb") as file:
        file.write(vectors)


def serve(client, root, sid, *, check_bridge=False):
    verified = False
    client.stdin.write(b"PM-A0-v1\n")
    client.stdin.flush()
    try:
        prepare(root, sid)
        ready = True
    except Exception:
        ready = False
    with ThreadPoolExecutor(max_workers=1) as pool:
        while True:
            pending = Future()
            if ready:
                job = pool.submit(run, root/"python.exe",
                                  ["-I", "-B", "minilm_worker.py", "int8", "reader-v1"],
                                  sid, pending=pending, timeout=90)
            try:
                header = client.stdout.read(4)
                if not header:
                    code = client.wait()
                    if check_bridge and not verified:
                        raise ValueError("Missing synthetic Bridge request")
                    return code
                size, = struct.unpack("<I", header)
                if not 0 < size <= 524288:
                    raise ValueError("invalid request")
                payload = client.stdout.read(size)
                if len(payload) != size:
                    raise ValueError("incomplete request")
                if check_bridge:
                    # Fail before any data reaches the model, including on a second request.
                    if verified or payload != b'["Replacement message\\nLocal test"]':
                        raise ValueError("Unexpected synthetic Bridge request")
                    verified = True
                try:
                    if not ready:
                        raise ValueError("reference preparation failed")
                    pending.set_result(payload)
                    raw, _ = job.result()
                    scores = result(raw)
                except Exception:
                    scores = b"[]"
                finally:
                    del payload
            finally:
                if not pending.done():
                    pending.set_result(None)
                    # An idle job can fail during cleanup. ThreadPoolExecutor
                    # waits on exit but does not propagate that exception.
                    if ready:
                        job.result()
                del pending
            client.stdin.write(struct.pack("<I", len(scores)) + scores)
            client.stdin.flush()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("archives", type=Path)
    parser.add_argument("models", type=Path)
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--lang", choices=["cs", "en", "auto"], default="auto")
    simulation = parser.add_mutually_exclusive_group()
    simulation.add_argument("--self-test", action="store_true")
    simulation.add_argument("--check-bridge", action="store_true")
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    if exe.name.lower() != "petr-mail.exe":
        return 2
    command = [str(exe), "--a0-reader", "--lang", args.lang]
    if args.self_test:
        command.append("--self-test")
    with profile() as (sid, identity), tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        stage(root, args.archives, args.models, identity, "int8")
        with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL) as client:
            return serve(client, root, sid, check_bridge=args.check_bridge)


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception:
        print("MiniLM A0 unavailable. Check the local files and Windows isolation.", file=sys.stderr)
        raise SystemExit(2) from None
