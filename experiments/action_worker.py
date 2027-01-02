"""Synthetic comparison only. Not staged or called by the reader."""
import hashlib
import json
from pathlib import Path
import sys

PIN = "1158b1b7d939321ad503288fc93e1c763ccbf1cea11376e77ba9237061e17cc5"


def actions():
    text = Path(__file__).with_name("actions-v1.txt").read_text(encoding="utf8")
    if hashlib.sha256(text.encode()).hexdigest() != PIN:
        raise ValueError("Unexpected action references")
    lines = [line.split("|") for line in text.splitlines()]
    if [line[0] for line in lines] != ["cs", "en", "sk"] * 15:
        raise ValueError("Unexpected languages")
    phrases = {s.casefold() for _, a, b in lines for s in (a, b) if s.strip()}
    if len(phrases) != 90:
        raise ValueError("Invalid pair")
    return [(a, b) for _, a, b in lines]


def score(encoder, texts):
    import numpy as np
    from minilm_worker import references
    from minilm_cpu import margins

    refs = references(encoder)
    pos, neg = (np.vstack([r[side] for r in refs.values()]).astype(np.float64)
                for side in range(2))
    pairs = actions()
    a, b = (np.vstack([encoder.encode(p[side]) for p in pairs]).astype(np.float64)
            for side in range(2))
    if a.shape != (45, 384) or a.shape != b.shape:
        raise ValueError("Unexpected segmentation")

    def fit(x, y):
        axis = x.T @ np.linalg.solve(x @ x.T + np.eye(len(x)), y)
        norm = np.linalg.norm(axis)
        if not np.isfinite(norm) or norm < 1e-8:
            raise ValueError("Invalid direction")
        return axis / norm

    center = (a + b).mean(axis=0) / 2
    old = fit(pos - neg, np.ones(len(pos)))
    paired = fit(a - b, np.ones(len(a)))
    balanced = fit(np.vstack((a, b)) - center, np.repeat([1., -1.], len(a)))
    axes = np.stack((old, paired, balanced, (old + paired) / 2))
    centers = np.stack(((pos + neg).mean(axis=0) / 2, center, center, center))
    rows = []
    for text in texts:
        chunks = encoder.encode(text)
        a0 = max(margins(chunks, refs).values())
        lengths = np.array([len(ids)-2 for ids in encoder.chunks(text)])
        scale = np.sqrt(np.minimum(lengths / 12., 1.))[:, None]
        evidence = chunks @ axes.T - (centers * axes).sum(axis=1)
        weighted = np.where(evidence > 0, evidence * scale, evidence)
        values = [a0, *weighted.max(axis=0), evidence[:, 1].max()]
        rows.append([len(chunks), *[round(float(x), 6) for x in values]])
    return rows


if __name__ == "__main__":
    try:
        from minilm_cpu import Encoder
        payload = sys.stdin.buffer.read(524289)
        texts = json.loads(payload.decode("ascii"))
        if (len(payload) > 524288 or type(texts) != list or len(texts) not in (180, 390)
                or any(type(t) != str or not t.strip() or "\0" in t for t in texts)):
            raise ValueError()
        data = json.dumps(score(Encoder(".", sys.argv[1] == "int8"), texts),
                          allow_nan=False).encode("ascii")
        if len(data) > 65536:
            raise ValueError()
        sys.stdout.buffer.write(data)
    except Exception:
        raise SystemExit(2) from None
