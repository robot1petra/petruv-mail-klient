"""Synthetic CPU controls inside the MiniLM AppContainer."""
import json
import sys
import time

def analyze():
    payload=sys.stdin.buffer.read(524289)
    if len(payload)>524288:
        raise ValueError()
    texts=json.loads(payload.decode("utf8"))
    if (type(texts)!=list or not 1<=len(texts)<=1000 or
        any(type(t)!=str or not t.strip() or "\0" in t for t in texts)):
        raise ValueError()
    from minilm_cpu import Encoder, margins
    encoder=Encoder(".",sys.argv[1]=="int8")
    if sys.argv[2:]==["bank-v1"]:
        import numpy as np
        from bank import bank,TAGS
        started=time.perf_counter()
        refs={tag:tuple(np.vstack([encoder.encode(phrase) for phrase in group])
                        for group in groups) for tag,groups in bank().items()}
        prepare_ms=round((time.perf_counter()-started)*1000,3)
        rows=[]
        for text in texts:
            scores=margins(encoder.encode(text),refs)
            rows.append([round(scores[tag],6) for tag in TAGS])
        return dict(rows=rows,prepare_ms=prepare_ms,
                    vector_bytes=sum(m.nbytes for pair in refs.values() for m in pair))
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
        out=json.dumps(analyze(),allow_nan=False).encode("ascii")
        if len(out)>65536:
            raise ValueError()
        sys.stdout.buffer.write(out)
    except Exception:
        raise SystemExit(2) from None
