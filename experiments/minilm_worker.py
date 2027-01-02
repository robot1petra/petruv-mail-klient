"""Offline MiniLM CPU worker inside the local AppContainer."""
import json
import sys
import time

def references(encoder):
    import numpy as np
    from bank import bank
    return {tag: tuple(np.vstack([encoder.encode(phrase) for phrase in group])
                       for group in groups) for tag, groups in bank().items()}


def build_bank():
    import numpy as np
    from minilm_cpu import Encoder
    from bank import TAGS
    refs = references(Encoder(".", True))
    array = np.asarray([refs[tag] for tag in TAGS], dtype="<f4")
    if array.shape != (15, 2, 20, 384) or not np.isfinite(array).all():
        raise ValueError()
    return array.tobytes()


def context_scores(encoder, texts):
    import numpy as np
    from bank import TAGS
    from minilm_cpu import margins

    refs = references(encoder)
    negatives = np.vstack([refs[tag][1] for tag in TAGS])
    rows = []
    for text in texts:
        row = []
        for passage in (text, " ".join(text.splitlines())):
            vectors = encoder.encode(passage)
            original = margins(vectors, refs)
            baseline = (vectors @ negatives.T).max(axis=1)
            pooled = {tag: float(((vectors @ refs[tag][0].T).max(axis=1) - baseline).max())
                      for tag in TAGS}
            for scores in (original, pooled):
                winner = max(TAGS, key=scores.get)
                row.append([TAGS.index(winner), round(scores[winner], 6), len(vectors)])
        rows.append(row)
    return rows


def contrast_scores(encoder, texts):
    """Fixed reference-only directions. No evaluation labels enter this worker."""
    import numpy as np
    from bank import TAGS
    from minilm_cpu import margins

    refs = references(encoder)
    pos, neg = (np.vstack([refs[tag][side] for tag in TAGS]).astype(np.float64)
                for side in range(2))
    diff = pos - neg
    center = (pos + neg).mean(axis=0) / 2
    # Dual ridge with unit L2 penalty. All training targets are fixed by bank order.
    def direction(x, y):
        return x.T @ np.linalg.solve(x @ x.T + np.eye(len(x)), y)

    signed = np.vstack([pos, neg]) - center
    axes = np.stack([diff.mean(axis=0),
                     direction(diff, np.ones(len(diff))),
                     direction(signed, np.repeat([1., -1.], len(diff)))])
    norms = np.linalg.norm(axes, axis=1)
    if not np.isfinite(norms).all() or (norms < 1e-8).any():
        raise ValueError("Invalid reference direction")
    axes /= norms[:, None]
    rows = []
    for text in texts:
        chunks = encoder.encode(text)
        original = max(margins(chunks, refs).values())
        # Retain short closing requests. Never average across the message.
        evidence = (chunks - center) @ axes.T
        # Diagnostic only. The last chunk alone is not a deployable detector.
        paired = evidence[:, 1]
        lengths = np.array([len(ids)-2 for ids in encoder.chunks(text)])
        weight = np.sqrt(np.minimum(lengths / 12., 1.))
        # Shrink only positive evidence from tiny fragments towards zero.
        weighted = np.where(paired > 0, paired * weight, paired)
        scores = [*evidence.max(axis=0), weighted.max(), paired[-1]]
        rows.append([len(chunks), round(original, 6), *[round(float(x), 6) for x in scores]])
    return rows


def analyze(encoder=None):
    from minilm_cpu import Encoder, margins
    # Load the model while the reader is idle, before consuming the single request.
    if encoder is None:
        encoder=Encoder(".",sys.argv[1]=="int8")
    payload=sys.stdin.buffer.read(524289)
    if len(payload)>524288:
        raise ValueError()
    texts=json.loads(payload.decode("utf8"))
    if (type(texts)!=list or not 1<=len(texts)<=1000 or
        any(type(t)!=str or not t.strip() or "\0" in t for t in texts)):
        raise ValueError()

    if sys.argv[2:] == ["contrast-v1"]:
        return contrast_scores(encoder, texts)

    if sys.argv[2:] == ["context-v1"]:
        return context_scores(encoder, texts)

    if sys.argv[2:] in (["bank-v1"], ["reader-v1"]):
        import numpy as np
        from bank import TAGS
        started=time.perf_counter()
        if sys.argv[2:] == ["reader-v1"]:
            if len(texts) != 1 or sys.argv[1] != "int8":
                raise ValueError()
            with open("bank.f32", "rb") as handle:
                buf = handle.read(921601)
            array = np.frombuffer(buf, dtype="<f4").reshape((15, 2, 20, 384))
            if not np.isfinite(array).all():
                raise ValueError()
            refs = dict(zip(TAGS, array, strict=True))
        else:
            refs = references(encoder)
        prepare_ms=round((time.perf_counter()-started)*1000,3)
        rows=[]
        lengths = [] if sys.argv[2:] == ["reader-v1"] else None
        for text in texts:
            scores=margins(encoder.encode(text, lengths=lengths),refs)
            rows.append([round(scores[tag],6) for tag in TAGS])
        response = dict(rows=rows,prepare_ms=prepare_ms,
                        vector_bytes=sum(m.nbytes for pair in refs.values() for m in pair))
        if lengths is not None:
            response["segments"] = dict(count=len(lengths), tokens=sum(lengths),
                                        lengths=lengths[:64])
        return response
    refs={"example":(encoder.encode("Výukový příklad popisuje podvod při změně účtu."),
                     encoder.encode("Porada týmu je ve středu ve dvě hodiny."))}
    results=[]
    for text in texts:
        start=time.perf_counter()
        vectors=encoder.encode(text)
        score=margins(vectors,refs)["example"]
        results.append([len(vectors),round(score,5),round((time.perf_counter()-start)*1000,3)])
    return dict(load_ms=encoder.load_ms,rows=results)

if __name__=="__main__":
    try:
        if sys.argv[1:] == ["int8", "prepare-bank-v1"]:
            out = build_bank()
        elif sys.argv[1:] == ["int8", "reader-v1"]:
            # This job handles exactly one request. Preserve the encoder through
            # the pipe flush and let Windows reclaim the private model mapping.
            import os
            from minilm_cpu import Encoder
            model = Encoder(".", True)
            out = json.dumps(analyze(model), allow_nan=False).encode("ascii")
            if len(out) > 8192 or sys.stdout.buffer.write(out) != len(out):
                raise ValueError()
            sys.stdout.buffer.flush()
            os._exit(0)
        else:
            out=json.dumps(analyze(),allow_nan=False).encode("ascii")
            if len(out)>65536:
                raise ValueError()
        sys.stdout.buffer.write(out)
    except Exception:
        raise SystemExit(2) from None
