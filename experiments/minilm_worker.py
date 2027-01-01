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
