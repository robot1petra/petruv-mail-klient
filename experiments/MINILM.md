# CPU probe A (#107)

Use a fresh Windows x64 CPython 3.11 environment with the hashed wheels. Provision tokenizer.json, minilm.onnx and minilm-int8.onnx as listed in models.json. The INT8 file targets AVX2. Run from repository root.

```powershell
python -m pip install --only-binary=:all: --require-hashes -r experiments/requirements-win-py311.txt
python -B experiments/minilm_cpu.py .build/ph-models --int8
python -B experiments/minilm_cpu.py .build/ph-models
```

Four synthetic controls cover Czech, English, Slovak and a long message ending with the positive reference. Each paragraph is split into chunks of up to 126 content tokens plus two special tokens. Mean pooling and L2 normalization precede cosine comparison. For each category, take the largest within-chunk difference of best positive and negative similarities.

One local run on two CPU threads with ONNX Runtime 1.23.2 gave the following timings in ms. Load excludes asset verification. Per-case times exclude reference preparation.

| Weights | Bytes with tokenizer | Load | CS | EN | SK | Long (5 chunks) |
|---|---:|---:|---:|---:|---:|---:|
| INT8 | 127535388 | 1269.26 | 7.10 | 6.41 | 8.37 | 151.68 |
| FP32 | 479383128 | 2346.46 | 11.39 | 9.01 | 10.80 | 236.80 |

The positive and negative controls deliberately reuse the references to check that the pipeline works. No recall, precision or production threshold follows from this. A separate reference bank and a held-out evaluation are still required.
