"""Versioned, non-actionable semantic reference pairs, separate from evaluation data."""
import hashlib
from pathlib import Path

TAGS="pressure fear authority secrecy login mfa payment account_change invoice voucher delivery document prize support qr".split()
PIN="8dd9c2713043a350616200ea545726a4bfa3312975e908c9ab643e0edcff9138"

def bank():
    text=Path(__file__).with_name("references-v1.txt").read_text(encoding="utf-8")
    if hashlib.sha256(text.encode()).hexdigest()!=PIN:
        raise ValueError("Reference version mismatch")
    lines=text.splitlines()
    if len(lines)!=5*len(TAGS):
        raise ValueError("Reference count")
    result={}
    seen=set()
    for i,tag in enumerate(TAGS):
        if lines[5*i]!=tag:
            raise ValueError("Reference order")
        positive,negative=[],[]
        for line in lines[5*i+1:5*i+5]:
            contexts,pos,neg=line.split("|")
            for context in contexts.split(";"):
                for phrase,target in [(pos,positive),(neg,negative)]:
                    item=f"{context} – {phrase}."
                    if not context or not phrase or item.casefold() in seen:
                        raise ValueError("Invalid pair")
                    target.append(item)
                    seen.add(item.casefold())
        if len(positive)!=20 or len(negative)!=20:
            raise ValueError("Unbalanced category")
        result[tag]=(positive,negative)
    return result
