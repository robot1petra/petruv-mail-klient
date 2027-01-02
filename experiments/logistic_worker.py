"""A1 study on pinned synthetic references. No application imports this worker."""
import json
import sys

METHODS = ("A0", "english", "adapted", "joint", "hard", "actions", "descriptions",
           "joint_mean", "joint_max")
ROBUST = ("A0", "joint", "hard", "actions", "balanced", "paired", "paired_hard",
          "paired_mean", "paired_max")
SEEDS = (17, 43, 101)
CURVE = ("A0", *[f"groups_{n}_seed_{seed}" for n in (5, 10) for seed in SEEDS],
         "paired", "paired_max")
STEPS = 160
L2 = 0.002


def partitions():
    # references-v1 has 5 contexts per row: CS, CS, EN, SK.
    # actions-v1 has aligned triples, one pair per language.
    return (["cs"]*10 + ["en"]*5 + ["sk"]*5)*15 + ["cs", "en", "sk"]*15


def fit(pos, neg, selection, initial=None, extra=None):
    """Balanced full-batch regularized logistic regression on 384-D embeddings."""
    import numpy as np
    x = np.concatenate((pos[selection], neg[selection]))
    n = len(x)//2
    if not n:
        raise ValueError("Empty training fold")
    weights = np.ones(2*n)
    if extra is not None:
        weights[n:] += 2*extra[selection]
        weights[n:] *= n/weights[n:].sum()
    weights /= 2*n
    y = np.repeat([1., 0.], n)
    w, b = (np.zeros(x.shape[1]), 0.) if initial is None else initial
    # Unit input norm, unpenalized intercept. The same step for all runs.
    for _ in range(STEPS):
        z = np.clip(x @ w + b, -40, 40)
        residual = weights * (1/(1+np.exp(-z)) - y)
        w = w - 1.8 * (x.T @ residual + L2*w)
        b = b - 1.8 * residual.sum()
    return w, b


def hard_examples(pos, neg):
    import numpy as np
    # Keep translations and contexts of the same training scenario together.
    groups = np.repeat(np.arange(15), 20).tolist() + np.repeat(np.arange(15, 30), 3).tolist()
    fold = np.array(groups) % 5
    mistakes = np.zeros(len(fold), dtype=bool)
    for k in range(5):
        w, b = fit(pos, neg, fold != k)
        mistakes[fold == k] = neg[fold == k] @ w + b >= 0
    return mistakes


def subsets(n, seed):
    import random
    rng = random.Random(seed)
    # Choose whole groups, including all translations and aligned contexts.
    left, right = list(range(15)), list(range(15))
    rng.shuffle(left)
    rng.shuffle(right)
    return ([i//20 in left[:n] for i in range(300)]
            + [i//3 in right[:n] for i in range(45)])


def pair_direction(pos, neg, selection):
    import numpy as np
    # Conditional logistic model on both orientations of each pair.
    # Average unit directions, so the 300 descriptions cannot swamp 45 actions.
    axes = []
    for mask in (selection, ~selection):
        delta = (pos-neg)[mask]
        w, _ = fit(delta, -delta, np.ones(len(delta), dtype=bool))
        axes.append(w / np.linalg.norm(w))
    w = np.mean(axes, axis=0)
    center = ((pos[selection]+neg[selection])/2).mean(axis=0)
    return w, -center @ w


def pair_models(pos, neg, selection, mistakes):
    import numpy as np
    w, b = pair_direction(pos, neg, selection)
    center = ((pos[selection]+neg[selection])/2).mean(axis=0)
    # Symmetric pair training alone cannot prioritize individual hard negatives.
    # Compare a second direction halfway towards the mined class model.
    regular, _ = fit(pos, neg, np.ones(len(pos), dtype=bool), extra=mistakes)
    mixed = (w / np.linalg.norm(w) + regular / np.linalg.norm(regular))/2
    return [(w, b), (mixed, -center @ mixed)]


def score(encoder, texts, mode):
    import numpy as np
    from action_worker import actions
    from minilm_worker import references
    from minilm_cpu import margins

    refs = references(encoder)
    phrases = actions()
    pos, neg = (np.vstack([*[r[j] for r in refs.values()],
                           *[encoder.encode(p[j]) for p in phrases]]).astype(np.float64)
                for j in range(2))
    if pos.shape != (345, 384) or neg.shape != pos.shape:
        raise ValueError("Unexpected reference segmentation")
    en = np.array(partitions()) == "en"
    all_pairs = np.ones(len(en), dtype=bool)
    action = np.arange(len(en)) >= 300
    mistakes = hard_examples(pos, neg)
    english = fit(pos, neg, en)
    fitted = [english, fit(pos, neg, ~en, initial=english), fit(pos, neg, all_pairs),
              fit(pos, neg, all_pairs, extra=mistakes), fit(pos, neg, action),
              fit(pos, neg, ~action)]
    if mode == "curve":
        masks = [np.array(subsets(n, seed)) for n in (5, 10) for seed in SEEDS]
        fitted = [pair_direction(pos[m], neg[m], action[m]) for m in masks]
        fitted.append(pair_direction(pos, neg, action))
    elif mode == "robust":
        combined = []
        for w, b in fitted[4:6]:
            norm = np.linalg.norm(w)
            combined.append((w / norm, b / norm))
        balanced = tuple((x+y)/2 for x, y in zip(*combined, strict=True))
        fitted = [*fitted[2:5], balanced, *pair_models(pos, neg, action, mistakes)]
    axes = np.stack([w for w, _ in fitted])
    biases = np.array([b for _, b in fitted])
    norms = np.linalg.norm(axes, axis=1)
    if not np.isfinite(norms).all() or min(norms) < 1e-8:
        raise ValueError("Invalid logistic direction")
    rows = []
    for text in texts:
        lengths = []
        chunks = encoder.encode(text, lengths=lengths)
        a0 = max(margins(chunks, refs).values())
        # Signed distance to the hyperplane. This is not a probability.
        evidence = (chunks @ axes.T + biases) / norms
        scale = np.sqrt(np.minimum(np.array(lengths)/12., 1.))[:, None]
        weighted = np.where(evidence > 0, evidence*scale, evidence)
        pool = evidence[:, 4 if mode == "robust" else 2]
        extra = [evidence[:, -1].max()] if mode == "curve" else [pool.mean(), pool.max()]
        values = [a0, *weighted.max(axis=0), *extra]
        rows.append([len(chunks), *[round(float(x), 6) for x in values]])
    return dict(rows=rows, hard=np.flatnonzero(mistakes).tolist())


if __name__ == "__main__":
    try:
        from minilm_cpu import Encoder
        payload = sys.stdin.buffer.read(524289)
        texts = json.loads(payload.decode("ascii"))
        if (len(payload) > 524288 or type(texts) != list or len(texts) != 570
                or any(type(t) != str or not t.strip() or "\0" in t for t in texts)):
            raise ValueError()
        if sys.argv[1:] not in (["robust"], ["curve"], []):
            raise ValueError()
        mode = sys.argv[1] if len(sys.argv) > 1 else "base"
        data = json.dumps(score(Encoder(".", True), texts, mode),
                          separators=(",", ":"),
                          allow_nan=False).encode("ascii")
        if len(data) > 65536:
            raise ValueError()
        sys.stdout.buffer.write(data)
    except Exception:
        raise SystemExit(2) from None
