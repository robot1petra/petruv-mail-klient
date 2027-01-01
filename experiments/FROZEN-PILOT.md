# MiniLM A0 and A1 development rehearsal (#120, #122)

Use the experimental branch only. This pilot does not enable alerts or change production thresholds. It does not open a mailbox. The final set and its labels remain outside this run.

## Public sources

Run `python -I experiments/public_inventory.py` from a clean Python 3.11 installation without credentials. Only the pinned GitHub archive is requested. The verifier checks its SHA-256 before parsing ZIP metadata, hashes image bytes without decoding them and compares the four feature CSVs in memory. It extracts no files and runs no archive code. A changed archive fails closed. [Manifest](public-sources.json) records the source decisions.

- [Czech collection](https://github.com/JanKlac/Czech-phishing-mail-detection/tree/b21e375dab915dd465da62c5d22a9abd14babb1d) contains two copies of each set. Both copies have equal image hash multisets and equivalent feature rows after parsing. There are 113 unique phishing and 114 unique legitimate images with no byte-identical cross-class pair. Counts alone cannot prove row order. The grammar and visual columns switch order across classes. Never infer labels from filenames or use directory names as model features. The README cites MIT for the project. Rights to use the underlying communications for training and model distribution remain unclear. No OCR or training performed.
- [MeAJOR v2](https://zenodo.org/records/18471483) describes 108,685 examples from multiple upstream corpora. Collection metadata alone cannot verify upstream terms or whether generic spam is labelled as phishing. Both file endpoints returned HTTP 500 in this environment. No payload verified.
- [Validation v3](https://doi.org/10.5281/zenodo.23954793) reports 2,000 English samples, 95% synthetic. DataCite metadata was accessible. Zenodo returned HTTP 500 here. Reserve this source for potential external checks only.

Zero public cases were admitted. No public split, language audit, campaign deduplication, de-identification or OCR quality claim is possible from this inventory.

## Reproduce the synthetic run

Use the CPU model files and development calibration instructions in [MINILM.md](MINILM.md) with the pinned synthetic manifest. The A0 score file must match this run exactly. This is a local Python experiment outside the application and outside AppContainer. Use only the bundled artificial inputs. NumPy 2.2.6, ONNX Runtime 1.23.2 and tokenizers 0.22.1 were used.

```powershell
python -B experiments/test_public_pilot.py
python -B experiments/frozen_pilot.py .build/ph-rehearsal-v1 .build/ph-models .build/dev-int8 .build/frozen-a1
```

Use a new output directory. Per-example scores and thresholds stay there. [Summary](frozen-dev.json) contains aggregate counts. Two CPU runs gave identical SHA-256 for each output. The summary hash was de7afa4892bb652f760258a498f5db1548ff87e160e4244abfe48802aa0607f3.

Each outer evaluation excludes one whole family. A0 uses the pinned INT8 category margins with either the original 1% calibration constraint or a 5% constraint. A1 concatenates mean and final normalized passage vectors, then fits class-balanced logistic regression with L2 0.01 and 300 deterministic full-batch updates from zero. It calibrates using inner held-out families only. The 210 samples have at most three passages. A separate 14-passage neutral smoke test matched the standalone final paragraph vector exactly.

| Method | Detected / 90 | False alerts / 120 | No usable threshold / 210 |
|---|---:|---:|---:|
| A0 original | 37 | 5 | 0 |
| A0 at 5% calibration limit | 44 | 5 | 0 |
| A1 at 5% calibration limit | 0 | 5 | 150 |
| A1 negative-only control | 0 | 6 | 0 |

An unavailable threshold never raises an alert. The post-hoc control sets the threshold just above the highest negative score that must be rejected to respect the validation budget, even if it detects no positive. It is a diagnostic only. The nominal FPR budget applies to calibration, with no guarantee on a held-out family.

A0 at 5% detected 17/30 CS, 11/30 EN and 16/30 SK. All five false positives were English marketing cases. Only 6/30 classic and 10/30 impersonation examples were detected, compared with 28/30 without a link. The seven artificial families each represent a single class. This strongly confounds class and template. Do not select a model from these numbers. The 60% development and 90% user goals remain unmet. A2, hard-negative sampling, training on cleared data and independent evaluation remain open.
