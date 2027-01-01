import re

def chunks(tokenizer, cls, sep, text):
    # Do not let an unrelated paragraph dilute a short closing request.
    for paragraph in text.splitlines():
        current = []
        for part in re.split(r"(?<=[.!?])\s+", paragraph):
            if not part.strip():
                continue
            ids = tokenizer.encode(part, add_special_tokens=False).ids
            if current and len(current)+len(ids) > 126:
                yield [cls, *current, sep]
                current = []
            for start in range(0, len(ids), 126):
                current += ids[start:start+126]
                if len(current) == 126:
                    yield [cls, *current, sep]
                    current = []
        if current:
            yield [cls, *current, sep]
