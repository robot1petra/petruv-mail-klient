"""Opt-in local A0 supervisor. No mailbox API, message files or network requests."""
import argparse
from concurrent.futures import Future, ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

# Run with python -I -B. Import only the adjacent trusted application modules.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from appcontainer import profile, run
from minilm_box import ARCHIVES, stage, unique

# The only persistent addition is the byte-identical public reference matrix.
# A saved matrix cannot supply its own integrity metadata.
BANK_SIZE = 15 * 2 * 20 * 384 * 4
BANK_SHA = "9fa5df9bd5da60929cafee84a748c5685959ba9089c35751c1bd53e82db56eb0"
RECIPE_SHA = "14bc7e9ab4488e4fff20ee60cf28d914859ef6995707eb54ff8f347487d38001"
BANK_NAME = f"minilm-a0-{BANK_SHA[:16]}.f32"


def recipe(root):
    digest = hashlib.sha256()
    for name in ("bank.py", "references-v1.txt", "minilm_worker.py", "minilm_cpu.py",
                 "segments.py", "models.json"):
        # Git may check the same sources out with either LF or CRLF.
        data = (root / name).read_text(encoding="utf-8").encode()
        digest.update(hashlib.sha256(data).digest())
    for _, pin in sorted(ARCHIVES.items()):
        digest.update(bytes.fromhex(pin))
    return digest.hexdigest()


def read_bank(path):
    try:
        if path.is_file() and path.stat().st_size == BANK_SIZE:
            with path.open("rb") as stream:
                data = stream.read(BANK_SIZE + 1)
            if len(data) == BANK_SIZE and hashlib.sha256(data).hexdigest() == BANK_SHA:
                return data
    except OSError:
        pass
    return None


def publish_bank(path, data):
    if len(data) != BANK_SIZE or hashlib.sha256(data).hexdigest() != BANK_SHA:
        return
    try:
        # Publish only a complete file. Never replace a file or link, even when
        # two supervisors prepare the same version concurrently.
        with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
            candidate = Path(tmp) / BANK_NAME
            with candidate.open("xb") as stream:
                stream.write(data)
            # Windows rename fails when the destination already exists.
            if sys.platform == "win32":
                os.rename(candidate, path)
    except OSError:
        # Read-only model folder or a competing writer.
        pass


def result(raw):
    if not 0 < len(raw) <= 8192:
        raise ValueError("invalid result length")
    reply = json.loads(raw.decode("ascii"), object_pairs_hook=unique)
    if type(reply) != dict or set(reply) != {"rows", "prepare_ms", "vector_bytes", "segments"}:
        raise ValueError("invalid result")
    rows = reply["rows"]
    if (reply["vector_bytes"] != 600 * 384 * 4 or type(rows) != list or len(rows) != 1
            or type(rows[0]) != list or len(rows[0]) != 15
            or any(type(x) not in (int, float) or not -2 <= x <= 2 for x in rows[0])):
        raise ValueError("invalid score")
    stats = reply["segments"]
    if type(stats) != dict or set(stats) != {"count", "tokens", "lengths"}:
        raise ValueError("invalid segment summary")
    count, tokens, lengths = stats["count"], stats["tokens"], stats["lengths"]
    if (type(count) != int or not 1 <= count <= 524288 or type(tokens) != int
            or type(lengths) != list or len(lengths) != min(64, count)
            or any(type(n) != int or not 1 <= n <= 126 for n in lengths)
            or not count-len(lengths) <= tokens-sum(lengths) <= 126*(count-len(lengths))):
        raise ValueError("invalid segment lengths")
    return json.dumps(dict(scores=rows[0], segments=stats), allow_nan=False,
                      separators=(",", ":")).encode("ascii")


def prepare(root, sid, models=None):
    cache = None
    if models is not None and recipe(root) == RECIPE_SHA:
        cache = models / BANK_NAME
    vectors = read_bank(cache) if cache else None
    reused = vectors is not None
    if not reused:
        # No message has entered this worker. On a different CPU a fresh
        # matrix may round differently. Use it for this run only.
        vectors, _ = run(root/"python.exe",
                         ["-I", "-B", "minilm_worker.py", "int8", "prepare-bank-v1"], sid)
        if len(vectors) != BANK_SIZE:
            raise ValueError("unexpected reference size")
        if cache:
            publish_bank(cache, vectors)
    # Copy the bytes just verified, never grant the sandbox the model directory.
    with (root/"bank.f32").open("xb") as file:
        file.write(vectors)
    return reused


def serve(client, root, sid, *, check_bridge=False, models=None):
    verified = False
    client.stdin.write(b"PM-A0-v2\n")
    client.stdin.flush()
    try:
        prepare(root, sid, models)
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
            return serve(client, root, sid, check_bridge=args.check_bridge, models=args.models)


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception:
        print("MiniLM A0 unavailable. Check the local files and Windows isolation.", file=sys.stderr)
        raise SystemExit(2) from None
