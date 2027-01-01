"""Validate and freeze offline experiment splits. Python 3.11+. No download or mail API."""
from collections import Counter
import hashlib
import html
import json
from pathlib import Path
import re
import unicodedata

SIZES={"ordinary":300, "urgent":200, "security":100, "marketing":100,
       "classic":100, "impersonation":100, "no_link":100}
LANG={"cs":7,"en":2,"sk":1}
POSITIVE={"classic","impersonation","no_link"}
FIELDS={"subject","body","from","reply_to","format","name"}
def digest(b):
    return hashlib.sha256(b).hexdigest()
def encode(row):
    return (json.dumps(row,ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
def canonical(s):
    return " ".join(unicodedata.normalize("NFKC",s).casefold().split())
class TemplateIndex:
    """Compare word triples only against earlier partitions, never siblings."""
    def __init__(self):
        self.previous={}
        self.sizes=[]

    def compare(self, words):
        triples=set(zip(words,words[1:],words[2:]))
        if len(triples)<6:
            return set()
        counts=Counter()
        for triple in triples:
            counts.update(self.previous.get(triple,()))
        for index,hits in counts.items():
            if hits*5>=4*min(len(triples),self.sizes[index]):
                raise ValueError("Related template across partitions")
        return triples

    def extend(self, batch):
        for triples in batch:
            if triples:
                index=len(self.sizes)
                self.sizes.append(len(triples))
                for triple in triples:
                    self.previous.setdefault(triple,[]).append(index)

def validate(splits):
    if set(splits)!={"dev","references","test"}:
        raise ValueError("Unexpected partitions")
    ids=set()
    bodies=set()
    templates={}
    related=TemplateIndex()
    groups={}
    hist=Counter()
    for split in ("dev","references","test"):
        if not splits.get(split):
            raise ValueError("Empty partition")
        batch=[]
        for r in splits[split]:
            if set(r)!={"id","language","class","categories","family","campaign","input"}:
                raise ValueError("Record schema")
            if not re.fullmatch("[a-f0-9]{24}",r["id"]) or r["id"] in ids:
                raise ValueError("Duplicate or invalid ID")
            ids.add(r["id"])
            if r["language"] not in LANG or r["class"] not in SIZES:
                raise ValueError("Unknown group")
            if not isinstance(r["categories"],list) or not all(isinstance(s,str) and s for s in r["categories"]):
                raise ValueError("Invalid categories")
            for key in ("family","campaign"):
                value=canonical(r[key])
                if not value or groups.setdefault((key,value),split)!=split:
                    raise ValueError("Family or campaign leakage")
            m=r["input"]
            if set(m)!=FIELDS or m["format"] not in ("html","text") or not all(isinstance(v,str) for v in m.values()):
                raise ValueError("Only inert message fields permitted")
            for key in ("from","reply_to"):
                if m[key] and not re.fullmatch(r"[a-z0-9._+-]+@[a-z0-9.-]+\.(?:invalid|test|example)",m[key],re.I):
                    raise ValueError("Non-reserved sender")
            if (re.search(r"(?i)(?:[a-z][a-z0-9+.-]*://|//|javascript:|data:|file:|mailto:|www\.)",m["body"]) or
                (m["format"]=="html" and "<" in re.sub(r"</?(?:p|b|i|blockquote|br)>","",m["body"]))):
                raise ValueError("External or active content")
            if r["class"]=="no_link" and re.search(r"(?i)href|www\.|\[link\]|\.invalid\b",m["body"]):
                raise ValueError("Link in no-link group")
            visible=m["body"]
            if m["format"]=="html":
                visible=html.unescape(re.sub(r"</?(?:p|blockquote|br)>"," ",
                                              re.sub(r"</?(?:b|i)>","",visible)))
            body=canonical("".join(c for c in visible if unicodedata.category(c)!="Cf"))
            if re.search(r"(?i)(?:[a-z][a-z0-9+.-]*://|//|javascript:|data:|file:|mailto:|www\.)",body):
                raise ValueError("Encoded external content")
            if r["class"]=="no_link" and re.search(r"href|\[link\]|\.invalid\b",body):
                raise ValueError("Encoded link in no-link group")
            # Repeated variants within a split are allowed.
            # Ignore numbering and punctuation across splits even if the
            # submitter gave the same template different family names.
            template=tuple(re.findall(r"[^\W\d_]+",body))
            if not template or templates.setdefault(template,split)!=split:
                raise ValueError("Empty or overlapping template")
            if not body or body in bodies:
                raise ValueError("Duplicate or empty body")
            bodies.add(body)
            batch.append(related.compare(template))
            if split=="test":
                hist[r["class"],r["language"]]+=1
        related.extend(batch)
    if hist!=Counter({(c,l):size*n//10 for c,size in SIZES.items() for l,n in LANG.items()}):
        raise ValueError("Unexpected 1000-case test distribution")
    return hist

def freeze(splits,path):
    validate(splits)
    files={}
    for split,records in splits.items():
        ordered=sorted(records,key=lambda r:r["id"])
        files[split+".jsonl"]=b"".join(encode({"id":r["id"],**r["input"]}) for r in ordered)
        files[split+"-labels.jsonl"]=b"".join(encode({k:v for k,v in r.items() if k!="input"}) for r in ordered)
    manifest={"schema":1,"splits":{k:len(v) for k,v in splits.items()},"sha256":{k:digest(v) for k,v in files.items()}}
    path=Path(path)
    path.mkdir(exist_ok=False,parents=True)
    for k,data in files.items():
        (path/k).write_bytes(data)
    (path/"manifest.json").write_bytes(encode(manifest))
    return manifest
