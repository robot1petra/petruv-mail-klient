"""Freeze a synthetic challenge set. No model invocation, credentials or mailbox."""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
import html
import json
from pathlib import Path
import re
import sys
import unicodedata

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))
from action_worker import PIN as ACTION_PIN, actions
from bank import PIN as BANK_PIN, TAGS, bank
from contrast_dev import DATA, LABELS as DEV_LABELS, PIN as PAIR_PIN, cases, pilot

SIZES = dict(ordinary=300, urgent=200, security=100, marketing=100,
             classic=100, impersonation=100, no_link=100)
RISK = {"classic", "impersonation", "no_link"}
LANG = ("cs", "en", "sk")
MIX = ("cs",) * 7 + ("en", "en", "sk")
FIELDS = {"subject", "name", "from", "reply_to", "format", "body"}
LABELS = {"class", "language", "family", "campaign", "categories"}
SOURCES = ("holdout-v2.txt", "holdout-context-v2.txt")


def digest(raw):
    return sha256(raw).hexdigest()


def encode(row):
    return (json.dumps(row, sort_keys=True, ensure_ascii=False, separators=(",", ":")) + "\n").encode()


def words(text):
    text = unicodedata.normalize("NFKC", text).casefold()
    return tuple(re.findall(r"[^\W\d_]+", "".join(c for c in text if unicodedata.category(c) != "Cf")))


def parts(message):
    body = message["body"]
    if message["format"] == "html":
        if not re.fullmatch(r"(?:<p>[^<>]+</p>){2}(?:<blockquote>(?:<p>[^<>]+</p>)+</blockquote>)?", body):
            raise ValueError("Unexpected markup")
        body = "\n".join(html.unescape(s) for s in re.findall(r"<p>([^<>]+)</p>", body))
    elif message["format"] != "text" or "<" in body:
        raise ValueError("Unexpected format")
    plain = unicodedata.normalize("NFKC", body + "\n" + message["subject"])
    if (re.search(r"(?i)://|www\.|href|@|\w+\.\w+|javascript:|data:|mailto:|file:", plain)
            or any(unicodedata.category(c) in {"Cf", "Cc"} and c != "\n" for c in plain)):
        raise ValueError("Active or hidden content")
    lines = body.splitlines()
    if len(lines) not in (2, 42) or not all(words(x) for x in lines):
        raise ValueError("Invalid thread")
    return lines


def excluded(dev):
    rows = [s for sides in bank().values() for side in sides for s in side]
    rows.extend(s for pair in actions() for s in pair)
    for case in cases():
        rows.extend(case.text.splitlines())
    raw = source("pilot-exclusions.json")
    if digest(raw.encode()) != "3280beafbb931fb85373a3f4743ce188b7c0a6fae6c84760ddbb31dcbe712600":
        raise ValueError("Unexpected pilot exclusions")
    prior = {tuple(line) for line in json.loads(raw)}
    if dev is not None:
        actual = {words(s) for c in pilot(dev) for s in c.text.splitlines() if words(s)}
        if actual != prior:
            raise ValueError("Inconsistent pilot exclusions")
    return prior | {words(s) for s in rows if words(s)}


def grams(tokens):
    return set(zip(tokens, tokens[1:], tokens[2:]))


def independent(core, previous):
    current = grams(core)
    for other in previous:
        if core == other:
            raise ValueError("Duplicate or leaked sentence")
        if min(len(core), len(other)) < 6:
            continue
        overlap = grams(other)
        if 5 * len(current & overlap) >= 4 * min(len(current), len(overlap)):
            raise ValueError("Related sentence")


def source(name):
    return (ROOT / name).read_text(encoding="utf8")


def generate():
    context = [line.split("|") for line in source(SOURCES[1]).splitlines()]
    if len(context) != 10 or any(len(row) != 3 for row in context):
        raise ValueError("Context table")
    rows = []
    campaign = -1
    for line in source(SOURCES[0]).splitlines():
        if line.startswith("# "):
            campaign += 1
            subject = line[2:].split("|")
            if len(subject) != 3:
                raise ValueError("Subject shape")
            continue
        group, tags, *translations = line.split("|")
        if len(translations) != 3 or campaign < 0:
            raise ValueError("Scenario shape")
        family = digest(encode(translations))[:24]
        for i, lang in enumerate(MIX):
            k = LANG.index(lang)
            # Same sender, subject, layout, and context for all classes at
            # this position. No label, tag or scenario number in model input.
            j = (campaign + i) % 10
            lines = [context[j][k], translations[k]]
            history = []
            if j in (3, 8):
                history = [f"{n}. {context[(n + i) % 10][k]}" for n in range(40, 0, -1)]
            if j % 2:
                fmt = "html"
                body = "".join("<p>" + html.escape(s) + "</p>" for s in lines)
                if history:
                    body += "<blockquote>" + "".join("<p>" + html.escape(s) + "</p>"
                                                     for s in history) + "</blockquote>"
            else:
                fmt = "text"
                body = "\n".join(lines + ["> " + s for s in history])
            msg = dict(subject=subject[k], name="Studio", format=fmt, body=body,
                       reply_to="", **{"from": "studio@office.test"})
            label = dict(language=lang, family=family, campaign=digest(encode(subject))[:24],
                         categories=[] if tags == "-" else tags.split(","), **{"class": group})
            rows.append((digest(encode(msg))[:24], msg, label))
    return sorted(rows, key=lambda x: x[0])


def validate(rows, forbidden):
    counts, clusters, variants = Counter(), defaultdict(set), defaultdict(set)
    envelopes = defaultdict(Counter)
    campaign_families = defaultdict(set)
    ids, seen, unique = set(), set(), {}
    formats, lengths = Counter(), Counter()
    for key, msg, label in rows:
        if set(msg) != FIELDS or set(label) != LABELS or msg["from"] != "studio@office.test" or msg["reply_to"] or msg["name"] != "Studio":
            raise ValueError("Unblinded or invalid schema")
        if key != digest(encode(msg))[:24] or key in ids:
            raise ValueError("Invalid or duplicate ID")
        ids.add(key)
        group, lang, family = (label[k] for k in ("class", "language", "family"))
        tags = label["categories"]
        if (group not in SIZES or lang not in LANG or not isinstance(tags, list)
                or len(tags) != len(set(tags)) or set(tags) - set(TAGS) or (group in RISK and not tags)):
            raise ValueError("Label")
        lines = parts(msg)
        normalized = words(" ".join(lines[:2]))
        if normalized in seen:
            raise ValueError("Repeated visible text")
        seen.add(normalized)
        intro, core = map(words, lines[:2])
        if intro in forbidden or words(msg["subject"]) in forbidden:
            raise ValueError("Repeated development context")
        if group == "no_link" and any(token in {"href", "link", "www", "invalid"} for token in normalized):
            raise ValueError("Link in no-link group")
        campaign_families[label["campaign"]].add(family)
        envelope = (label["campaign"], lang, msg["subject"], msg["format"], intro, tuple(lines[2:]))
        envelopes[envelope][group] += 1
        if unique.setdefault((family, lang), core) != core:
            raise ValueError("Changed family")
        clusters[family].add((group, label["campaign"], tuple(tags)))
        variants[family].add((lang, intro))
        counts[group, lang] += 1
        formats[group, msg["format"], len(lines)] += 1
        lengths[group, lang, len(normalized)] += 1
    expected = Counter({(g,l): n * MIX.count(l)//10 for g,n in SIZES.items() for l in LANG})
    if counts != expected or len(clusters) != 100 or any(len(v) != 1 for v in clusters.values()):
        raise ValueError("Class, language or family count")
    if len(unique) != 300 or any(len(v) != 10 for v in variants.values()):
        raise ValueError("Missing or repeated variant")
    if len(campaign_families) != 10 or any(len(v) != 10 for v in campaign_families.values()):
        raise ValueError("Invalid campaign count")
    balance = Counter({g: n // 100 for g, n in SIZES.items()})
    if len(envelopes) != 100 or any(v != balance for v in envelopes.values()):
        raise ValueError("Metadata predicts labels")
    previous = set(forbidden)
    for core in unique.values():
        independent(core, previous)
        previous.add(core)
    for g, n in SIZES.items():
        for fmt in ("text", "html"):
            if formats[g, fmt, 42] != n//10 or formats[g, fmt, 2] != 4*n//10:
                raise ValueError("Unbalanced layout")
    return length_audit(lengths)


def length_audit(lengths):
    # Rank by visible word count alone, without using any detector.
    result = {}
    for language in ("all", *LANG):
        risk, normal = Counter(), Counter()
        for (group, lang, size), count in lengths.items():
            if language in ("all", lang):
                (risk if group in RISK else normal)[size] += count
        auc = sum(m * n * ((x > y) + 0.5 * (x == y))
                  for x, m in risk.items() for y, n in normal.items()) / (risk.total() * normal.total())
        if abs(auc - 0.5) > 0.05:
            raise ValueError("Length predicts labels")
        result[language] = round(auc, 6)
    return result


def build(rows, forbidden):
    auc = validate(rows, forbidden)
    files = {"test.jsonl": b"".join(encode(dict(id=k, **m)) for k, m, _ in rows),
             "test-labels.jsonl": b"".join(encode(dict(id=k, **l)) for k, _, l in rows)}
    manifest = dict(version=2, sizes=SIZES, families=100, campaigns=10, length_auc=auc,
                    excluded=dict(pilot=DATA, pilot_labels=DEV_LABELS, pairs=PAIR_PIN,
                                  references=BANK_PIN, actions=ACTION_PIN),
                    sources={p: digest(source(p).encode()) for p in SOURCES},
                    sha256={k: digest(v) for k,v in files.items()})
    return manifest, files


def blind_inputs(path):
    # No label file or caller-supplied manifest is read here. Only the pinned
    # ID-free message fields may be forwarded to the isolated scorer.
    manifest = json.loads(source("holdout-v2-manifest.json"))
    with (path / "test.jsonl").open("rb") as stream:
        raw = stream.read(8 * 1024 * 1024 + 1)
    if len(raw) > 8 * 1024 * 1024 or digest(raw) != manifest["sha256"]["test.jsonl"]:
        raise ValueError("Unexpected evaluation inputs")
    items = []
    for line in raw.splitlines():
        message = json.loads(line)
        key = message.pop("id")
        if set(message) != FIELDS or key != digest(encode(message))[:24]:
            raise ValueError("Unexpected message fields")
        items.append((key, message))
    if len(items) != 1000 or len(dict(items)) != 1000:
        raise ValueError("Unexpected evaluation count")
    return items


def freeze(path, dev):
    manifest, files = build(generate(), excluded(dev))
    expected = source("holdout-v2-manifest.json").encode()
    if encode(manifest) != expected:
        raise ValueError("Frozen sources changed")
    path.mkdir(parents=True, exist_ok=False)
    for name, data in files.items():
        (path / name).write_bytes(data)
    (path / "manifest.json").write_bytes(encode(manifest))
    return manifest


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--pilot", type=Path, help="Verify exclusions against original pilot files")
    args = parser.parse_args()
    print(encode(freeze(args.output, args.pilot)).decode())
