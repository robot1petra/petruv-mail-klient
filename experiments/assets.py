"""Offline model verification. The worker never downloads missing data."""
import hashlib
import json
from pathlib import Path

def verified(directory, name):
    manifest = json.loads(Path(__file__).with_name("models.json").read_text(encoding="utf-8"))
    row, = [r for r in manifest if r["file"] == name]
    root = Path(directory).resolve(strict=True)
    file = (root / name).resolve(strict=True)
    if file.parent != root or file.stat().st_size != row["bytes"]:
        raise ValueError("Invalid asset")
    with file.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != row["sha256"]:
            raise ValueError("Asset digest mismatch")
    return file
