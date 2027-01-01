"""Public inventory only. Do not extract files, decode images or join labels by row."""
from collections import Counter
import csv
from hashlib import sha256
from io import BytesIO, StringIO
import json
from urllib.request import build_opener, HTTPRedirectHandler
from zipfile import ZipFile

REV = "b21e375dab915dd465da62c5d22a9abd14babb1d"
PROJECT = "JanKlac/Czech-phishing-mail-detection"
URL = f"https://codeload.github.com/{PROJECT}/zip/{REV}"
DIGEST = "5b8358776508530e20dc033d9a82d2ce3b0544574a8f5494ab558dba811aa9d7"
LIMIT = 32 * 1024**2


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args):
        raise ValueError("unexpected redirect")


def annotations(data):
    reader = csv.reader(StringIO(data.decode("utf-8-sig")), delimiter=";", strict=True)
    fields = next(reader)
    if len(set(fields)) != len(fields) or len(fields) != 7:
        raise ValueError("invalid feature schema")
    rows = []
    for row in reader:
        if not row:
            continue
        if len(row) != len(fields) or set(row) - {"0", "1"}:
            raise ValueError("unexpected feature values")
        rows.append(dict(zip(fields, row)))
    return fields, rows


def inventory(raw):
    if len(raw) > LIMIT or sha256(raw).hexdigest() != DIGEST:
        raise ValueError("unapproved archive")
    prefix = f"{PROJECT.split('/')[1]}-{REV}/"
    result = {"url": URL, "revision": REV, "sha256": DIGEST, "bytes": len(raw),
              "approved_for_training": False, "admitted": 0}
    seen = {}
    schemas = {}
    with ZipFile(BytesIO(raw)) as z:
        names = z.namelist()
        if len(names) != len(set(names)) or sum(i.file_size for i in z.infolist()) > 4 * LIMIT:
            raise ValueError("archive limits")
        for kind, expected in (("Phish", 113), ("Valid", 114)):
            copies = []
            for folder in ("Dataset", kind + "Dataset"):
                base = prefix + folder + "/" + kind
                data = z.read(base + "Labeled.csv")
                fields, rows = annotations(data)
                images = Counter(sha256(z.read(name)).hexdigest() for name in names
                                 if name.startswith(base + "Images/")
                                 and name.lower().endswith((".png", ".jpg", ".jpeg")))
                if not (images.total() == len(rows) == expected):
                    raise ValueError("inventory mismatch")
                copies.append((fields, rows, images, sha256(data).hexdigest()))
            a, b = copies
            if a[1] != b[1] or a[2] != b[2]:
                raise ValueError("conflicting duplicate directories")
            schemas[kind] = a[0]
            seen[kind] = set(a[2])
            result[kind] = {
                "csv_sha256": [a[3], b[3]], "rows_per_copy": len(a[1]),
                "images_both_copies": a[2].total() * 2, "distinct_images": len(a[2]),
                "feature_rows_equal": True, "image_multisets_equal": True,
                "row_to_image_key": False,
            }
    if set(schemas["Phish"]) != set(schemas["Valid"]):
        raise ValueError("incompatible columns")
    result["same_column_order"] = schemas["Phish"] == schemas["Valid"]
    result["cross_label_images"] = len(seen["Phish"] & seen["Valid"])
    return result


if __name__ == "__main__":
    with build_opener(NoRedirect).open(URL, timeout=90) as response:
        payload = response.read(LIMIT + 1)
    print(json.dumps(inventory(payload), indent=2, sort_keys=True))
